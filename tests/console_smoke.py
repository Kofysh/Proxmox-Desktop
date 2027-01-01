import http.server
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
    def do_GET(self):
        if urlsplit(self.path).path == "/":
            self.server.requests.put((parse_qs(urlsplit(self.path).query), self.headers.get("Cookie")))
            body = b"<html><title>Console fixture</title><body>Guest console</body></html>"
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


def exercise(binary, server, viewer, ticket):
    query = "console=kvm&novnc=1" if viewer == "kvm" else "console=lxc&xtermjs=1"
    if viewer == "shell":
        query = "console=shell&xtermjs=1"
    else:
        query += "&vmid=100"
    url = f"https://localhost:{server.server_port}/?{query}&node=fixture"
    process = subprocess.Popen(
        [str(binary), "--console-window", url],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
    )
    try:
        process.stdin.write(ticket.encode() + b'\n')
        process.stdin.flush()
        params, cookie = wait_request(server, process)
        assert params["console"] == [viewer], params
        expected = f"PVEAuthCookie={ticket}"
        if ticket:
            assert cookie and expected in cookie.split("; "), "Password ticket was not delivered to fixture"
        else:
            assert not cookie or "PVEAuthCookie=" not in cookie, "Private console inherited a previous ticket"
        assert process.stdout.read(1) == b"\x01", "Console did not acknowledge launch"
        process.stdin.write(b"q")
        process.stdin.flush()
        assert process.wait(timeout=10) == 0, "Console did not close cleanly"
        print(f"{viewer}: HTTPS navigation, private cookie and controlled shutdown verified")
    finally:
        if process.poll() is None:
            process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        process.stdin.close()
        process.stdout.close()


def main():
    binary, cert, key = map(Path, sys.argv[1:])
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture)
    server.requests = Queue()
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        exercise(binary.resolve(), server, "kvm", TICKET)
        exercise(binary.resolve(), server, "shell", TICKET)
        exercise(binary.resolve(), server, "lxc", "")
        exercise(binary.resolve(), server, "lxc", TICKET)
    finally:
        server.shutdown()
        server.server_close()
        thread.join()


if __name__ == "__main__":
    main()
