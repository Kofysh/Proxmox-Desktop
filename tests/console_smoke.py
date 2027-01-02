import http.server
import hashlib
import base64
import os
import tempfile
import ssl
import subprocess
import sys
import threading
import time
from pathlib import Path
from queue import Queue, Empty
from urllib.parse import parse_qs, urlsplit

TICKET = "PVE:fixture-console-ticket"


class Fixture(http.server.BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def do_GET(self):
        if urlsplit(self.path).path == '/socket':
            key = self.headers.get('Sec-WebSocket-Key')
            if not key or self.headers.get('Upgrade', '').lower() != 'websocket':
                self.send_error(400)
                return
            accept = base64.b64encode(hashlib.sha1((key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
            self.send_response(101)
            self.send_header('Upgrade', 'websocket')
            self.send_header('Connection', 'Upgrade')
            self.send_header('Sec-WebSocket-Accept', accept)
            self.end_headers()
            self.connection.settimeout(10)
            header = self.rfile.read(2)
            if len(header) == 2 and header[0] == 0x81 and header[1] == (0x80 | len(b'fixture-console')):
                mask = self.rfile.read(4)
                data = self.rfile.read(header[1] & 0x7f)
                payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(data))
                self.server.sockets.put((payload, self.headers.get('Cookie')))
            self.close_connection = True
            return
        if urlsplit(self.path).path == "/":
            self.server.requests.put((parse_qs(urlsplit(self.path).query), self.headers.get("Cookie")))
            body = b"""<html><title>Console fixture</title><body style="margin:0;background:#112233;color:white"><div id="paint" style="width:160px;height:110px;background:#d52ac7">Guest console</div><script>
             const socket = new WebSocket('wss://' + location.host + '/socket');
             socket.onopen = () => socket.send('fixture-console');
             </script></body></html>"""
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            self.send_error(404)

    def log_message(self, *_):
        pass


def wait_request(server, process, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"Console process exited with {process.returncode}")
        try:
            return server.requests.get(timeout=0.25)
        except Empty:
            pass
    raise RuntimeError("HTTPS console fixture did not receive a request")


def exercise(binary, server, viewer, ticket, pin, config, host="localhost"):
    query = "console=kvm&novnc=1" if viewer == "kvm" else "console=lxc&xtermjs=1"
    if viewer == "shell":
        query = "console=shell&xtermjs=1"
    else:
        query += "&vmid=100"
    url = f"https://{host}:{server.server_port}/?{query}&node=fixture"
    process = subprocess.Popen(
        [str(binary), "--console-fixture", url, pin],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        env={**os.environ, "XDG_CONFIG_HOME": str(config)},
    )
    try:
        process.stdin.write(ticket.encode())
        process.stdin.close()
        params, cookie = wait_request(server, process)
        assert params["console"] == [viewer], params
        expected = f"PVEAuthCookie={ticket}"
        if ticket:
            assert cookie and expected in cookie.split("; "), "Password ticket was not delivered to fixture"
        else:
            assert not cookie or "PVEAuthCookie=" not in cookie, "Private console inherited a previous ticket"
        payload, websocket_cookie = server.sockets.get(timeout=30)
        assert payload == b"fixture-console", payload
        if ticket:
            assert websocket_cookie and expected in websocket_cookie.split("; ")
        windows = subprocess.check_output(
            ["xdotool", "search", "--onlyvisible", "--name", "^Proxmox Desktop"], text=True
        ).splitlines()
        assert len(windows) == 1, f"Expected a single application window, got {windows}"
        title = subprocess.check_output(["xdotool", "getwindowname", windows[0]], text=True).strip()
        assert title == "Proxmox Desktop", title
        # A successful network request does not prove that the native child was painted.
        for _ in range(20):
            histogram = subprocess.check_output(["import", "-window", "root", "-depth", "8", "-format", "%c", "histogram:info:-"], text=True)
            pixels = sum(int(line.strip().split(":")[0]) for line in histogram.splitlines() if "#D52AC7" in line.upper())
            if pixels > 3000:
                break
            time.sleep(0.5)
        else:
            raise AssertionError("The console loaded over HTTPS/WSS but its pixels were not visible")
        print(f"{viewer} via {host}: self-signed HTTPS/WSS, private cookie and visible single-window rendering verified")
    finally:
        if process.poll() is None:
            process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        if not process.stdin.closed:
            process.stdin.close()
        process.stdout.close()


def main():
    binary, cert, key = map(Path, sys.argv[1:])
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    server.requests = Queue()
    server.sockets = Queue()
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        der = ssl.PEM_cert_to_DER_cert(cert.read_text())
        pin = ":".join(f"{byte:02X}" for byte in hashlib.sha256(der).digest())
        with tempfile.TemporaryDirectory() as config:
            for viewer, ticket in (("kvm", TICKET), ("shell", TICKET), ("lxc", ""), ("lxc", TICKET)):
                exercise(binary.resolve(), server, viewer, ticket, pin, config)
            exercise(binary.resolve(), server, "lxc", TICKET, pin, config, "127.0.0.1")
            url = f"https://localhost:{server.server_port}/?console=shell&xtermjs=1&node=fixture"
            rejected = subprocess.run(
                [str(binary.resolve()), "--console-fixture", url, ":".join(["00"] * 32)],
                input=TICKET.encode(), stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30,
            )
            assert rejected.returncode != 0, "A different certificate was incorrectly approved"
            assert server.requests.empty(), "Unexpected HTTPS request with a mismatched fingerprint"
            print("Wrong fingerprint rejected before navigation")
    finally:
        server.shutdown()
        server.server_close()
        thread.join()


if __name__ == "__main__":
    main()
