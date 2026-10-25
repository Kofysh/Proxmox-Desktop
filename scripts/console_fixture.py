"""Loopback-only HTTPS fixture for the published Windows app's console smoke test.

It models pveproxy's cookie-authenticated page, CSRF API call and WebSocket
handshake. It does not implement xterm.js or replace a real Proxmox integration test.
All credentials/certificates used here are generated test data.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import ssl
import subprocess
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, unquote, urlsplit

TICKET = "PVE:smoke@pam:123::test+/="
CSRF = "test-csrf"
state = {"pages": [], "websockets": [], "confirmed": [], "failures": [], "resources": [], "history": [], "changes": []}
lock = threading.Lock()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--directory", type=Path, required=True)
    args = parser.parse_args()
    directory = args.directory
    directory.mkdir(parents=True, exist_ok=True)
    openssl = shutil.which("openssl") or str(Path(os.environ.get("ProgramFiles", "")) / "Git/usr/bin/openssl.exe")
    cert, key = directory / "cert.pem", directory / "key.pem"
    subprocess.run([openssl, "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                    "-subj", "/CN=localhost", "-keyout", str(key), "-out", str(cert)],
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def record(kind, value):
        with lock:
            state[kind].append(value)
            temporary = directory / "state.tmp"
            temporary.write_text(json.dumps(state), encoding="utf-8")
            temporary.replace(directory / "state.json")

    storages = [{"storage": "local", "type": "dir", "path": "/var/lib/vz", "content": "images,rootdir,iso,backup", "digest": "fixture"}]
    task = "UPID:pve:00000001:00000001:00000001:vzdump:102:smoke@pam:"

    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *_):
            pass  # Never log authentication headers or form contents.

        def reply(self, value, status=200, content_type="application/json"):
            body = (value if isinstance(value, str) else json.dumps({"data": value})).encode()
            self.send_response(status)
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def authenticated(self):
            cookies = dict(part.strip().split("=", 1) for part in self.headers.get("Cookie", "").split(";") if "=" in part)
            if unquote(cookies.get("PVEAuthCookie", "")) == TICKET:
                return True
            record("failures", "Missing session cookie: " + urlsplit(self.path).path)
            self.reply(None, 401)
            return False

        def do_GET(self):
            uri = urlsplit(self.path)
            query = parse_qs(uri.query)
            if uri.path.endswith("/version"):
                return self.reply({"version": "8.4.0"})
            if uri.path.endswith("/access/domains"):
                return self.reply([{"realm": "pam", "type": "pam"}])
            if not self.authenticated():
                return
            if uri.path == "/":
                if not uri.query:
                    record("pages", "administration")
                    return self.reply("<!doctype html><title>Full Proxmox administration fixture</title><h1>Datacenter</h1><p>Authenticated administration session</p>", content_type="text/html")
                vmid = int(query.get("vmid", ["0"])[0])
                expected_type = "kvm" if vmid == 101 else "lxc"
                if query.get("console") != [expected_type] or query.get("xtermjs") != ["1"]:
                    record("failures", "Invalid VM/container console URL")
                    return self.reply(None, 400)
                record("pages", vmid)
                kind = "qemu" if vmid == 101 else "lxc"
                # Like Proxmox, render CSRF state only after validating the
                # first document request's authentication cookie.
                return self.reply("""<!doctype html><title>Console transport fixture</title>
<style>html,body{margin:0;background:#000;color:#ddd;font:13px Consolas,monospace}p{margin:8px}</style>
<p id="result">Connecting</p><script>
(async () => {
  if (!document.cookie.split(';').some(c => c.trim().startsWith('PVEAuthCookie=')))
    throw new Error('Proxmox authOK requires a script-readable session cookie');
  const path = '/api2/json/nodes/pve/KIND/VMID/';
  const response = await fetch(path + 'termproxy', {
    method: 'POST', headers: {'CSRFPreventionToken': 'test-csrf'}, body: 'websocket=1'
  });
  if (!response.ok) throw new Error('Proxy authentication failed');
  const socket = new WebSocket('wss://' + location.host + path + 'vncwebsocket?port=5900&vncticket=test-vnc');
  socket.onmessage = async () => {
    await fetch('/confirmed?vmid=VMID', {method: 'POST', headers: {'CSRFPreventionToken': 'test-csrf'}});
    document.getElementById('result').textContent = 'Authenticated console transport passed';
    socket.close();
  };
})();</script>""".replace("KIND", kind).replace("VMID", str(vmid)), content_type="text/html")
            if uri.path.endswith("/vncwebsocket"):
                vmid = int(uri.path.split("/")[-2])
                if query.get("vncticket") != ["test-vnc"]:
                    return self.reply(None, 401)
                accept = base64.b64encode(hashlib.sha1((self.headers["Sec-WebSocket-Key"] +
                    "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
                self.send_response(101)
                self.send_header("Upgrade", "websocket")
                self.send_header("Connection", "Upgrade")
                self.send_header("Sec-WebSocket-Accept", accept)
                self.end_headers()
                self.wfile.write(b"\x81\x05ready")
                self.wfile.flush()
                record("websockets", vmid)
                self.close_connection = True
                return
            if uri.path.endswith("/nodes"):
                record("resources", "nodes")
                return self.reply([{"node": "pve", "status": "online", "cpu": 0.1, "mem": 1073741824, "maxmem": 4294967296}])
            if uri.path.endswith("/rrddata"):
                vmid = int(uri.path.split("/")[-2])
                record("history", vmid)
                return self.reply([{"time": 1700000000 + i * 60, "cpu": i / 100, "mem": 512, "maxmem": 1024} for i in range(10)])
            resources = {
                "/api2/json/cluster/status": [{"type": "cluster", "name": "smoke-cluster", "quorate": 1, "nodes": 1}],
                "/api2/json/pools": [{"poolid": "smoke-pool", "comment": "Fixture"}],
                "/api2/json/cluster/ha/resources": [{"sid": "vm:101", "state": "started"}],
                "/api2/json/cluster/replication": [{"id": "101-0", "target": "pve2", "schedule": "*/15"}],
                "/api2/json/cluster/backup": [{"id": "backup-1", "storage": "local", "schedule": "daily", "enabled": 1}],
                "/api2/json/cluster/firewall/rules": [{"pos": 0, "type": "in", "action": "ACCEPT", "enable": 0, "digest": "fixture"}],
                "/api2/json/storage": storages,
                "/api2/json/nodes/pve/storage": [{"storage": "local", "content": "backup,iso,images,rootdir", "active": 1, "enabled": 1, "used": 1073741824, "total": 4294967296}],
                "/api2/json/nodes/pve/network": [{"iface": "vmbr0", "type": "bridge", "address": "192.168.1.2", "netmask": "255.255.255.0", "gateway": "192.168.1.1", "active": 1, "autostart": 1}],
                "/api2/json/nodes/pve/storage/local/content": [{"volid": "local:backup/vzdump-lxc-102.tar.zst", "vmid": 102, "size": 1048576, "format": "tar.zst"}],
                "/api2/json/access/users": [{"userid": "smoke@pam", "enable": 1, "firstname": "Smoke"}],
                "/api2/json/access/groups": [{"groupid": "operators", "comment": "Test group"}],
                "/api2/json/access/roles": [{"roleid": "PVEAuditor", "privs": "Sys.Audit"}],
                "/api2/json/access/acl": [{"path": "/", "type": "user", "ugid": "smoke@pam", "roleid": "PVEAuditor", "propagate": 1}],
                "/api2/json/nodes/pve/tasks": [{"upid": task, "type": "vzdump", "id": "102", "user": "smoke@pam", "status": "OK"}],
                "/api2/json/nodes/pve/tasks/" + task + "/status": {"status": "stopped", "exitstatus": "OK"},
                "/api2/json/nodes/pve/tasks/" + task + "/log": [{"n": 1, "t": "TASK OK"}],
            }
            decoded = unquote(uri.path)
            if decoded in resources:
                record("resources", decoded)
                return self.reply(resources[decoded])
            if uri.path.endswith("/qemu"):
                return self.reply([{"vmid": 101, "name": "smoke-vm", "status": "running"}])
            if uri.path.endswith("/lxc"):
                return self.reply([{"vmid": 102, "name": "smoke-container", "status": "running"}])
            self.reply(None, 404)

        def do_POST(self):
            body = self.rfile.read(int(self.headers.get("Content-Length", 0))).decode()
            uri = urlsplit(self.path)
            if uri.path.endswith("/access/ticket"):
                form = parse_qs(body)
                if form.get("username") != ["smoke@pam"] or form.get("password") != ["test-only"]:
                    return self.reply(None, 401)
                return self.reply({"ticket": TICKET, "CSRFPreventionToken": CSRF, "username": "smoke@pam"})
            if not self.authenticated():
                return
            if self.headers.get("CSRFPreventionToken") != CSRF:
                record("failures", "Missing CSRF token")
                return self.reply(None, 401)
            if uri.path.endswith("/termproxy"):
                return self.reply({"port": 5900, "ticket": "test-vnc"})
            if uri.path == "/confirmed":
                record("confirmed", int(parse_qs(uri.query)["vmid"][0]))
                return self.reply(None)
            if uri.path == "/api2/json/storage":
                form = {key: values[0] for key, values in parse_qs(body).items()}
                if form.get("storage") != "smoke-storage" or form.get("type") != "dir":
                    return self.reply(None, 400)
                storages.append(form)
                record("changes", "create-storage")
                return self.reply(None)
            self.reply(None, 404)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    (directory / "ready.json").write_text(json.dumps({"port": server.server_port}), encoding="utf-8")
    server.serve_forever()


if __name__ == "__main__":
    main()
