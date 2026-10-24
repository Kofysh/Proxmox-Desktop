"""Minimal SPICE wire fixture: CONNECT, TLS, RSA ticket, display and inputs.

Test protocol endpoints only; not a QEMU guest or a replacement for real-server
testing. All keys and tickets are generated disposable test data.
"""
import socketserver
import ssl
import struct
import subprocess
import threading

PASSWORD = "spice-test-ticket"
HOST = "signed-test-proxy-ticket"


def start_spice_fixture(directory, openssl, cert, key, record):
    private = directory / "spice-rsa.pem"
    public = directory / "spice-rsa.der"
    subprocess.run([openssl, "genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:1024", "-out", str(private)],
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run([openssl, "pkey", "-in", str(private), "-pubout", "-outform", "DER", "-out", str(public)],
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    pubkey = public.read_bytes()
    assert len(pubkey) == 162
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(cert, key)

    def read_exact(stream, length):
        data = b""
        while len(data) < length:
            chunk = stream.recv(length - len(data))
            if not chunk:
                raise EOFError()
            data += chunk
        return data

    def message(kind, body):
        return struct.pack("<HI", kind, len(body)) + body

    class Handler(socketserver.BaseRequestHandler):
        def handle(self):
            try:
                self.request.settimeout(15)
                header = b""
                while not header.endswith(b"\r\n\r\n") and len(header) < 8192:
                    header += read_exact(self.request, 1)
                if not header.startswith(("CONNECT " + HOST + ":61000 HTTP/1.1\r\n").encode()):
                    record("failures", "Invalid SPICE proxy CONNECT target")
                    return
                self.request.sendall(b"HTTP/1.1 200 Connection established\r\n\r\n")
                with context.wrap_socket(self.request, server_side=True) as stream:
                    magic, major, minor, length = struct.unpack("<4sIII", read_exact(stream, 16))
                    if magic != b"REDQ" or major != 2 or length > 4096:
                        record("failures", "Invalid SPICE link header")
                        return
                    link = read_exact(stream, length)
                    channel = link[4]
                    reply = struct.pack("<I", 0) + pubkey + struct.pack("<IIII", 1, 0, 178, 11)
                    stream.sendall(struct.pack("<4sIII", b"REDQ", 2, 2, len(reply)) + reply)
                    mechanism = struct.unpack("<I", read_exact(stream, 4))[0]
                    encrypted = read_exact(stream, 128)
                    decrypted = subprocess.run([openssl, "pkeyutl", "-decrypt", "-inkey", str(private),
                        "-pkeyopt", "rsa_padding_mode:oaep", "-pkeyopt", "rsa_oaep_md:sha1"],
                        input=encrypted, capture_output=True, check=True).stdout
                    if mechanism != 1 or decrypted != PASSWORD.encode() + b"\x00":
                        record("failures", "SPICE ticket authentication failed")
                        return
                    stream.sendall(struct.pack("<I", 0))
                    record("spice_channels", channel)
                    if channel == 1:
                        stream.sendall(message(103, struct.pack("<8I", 42, 1, 3, 2, 0, 0, 0, 0)))
                    elif channel == 2:
                        stream.sendall(message(314, struct.pack("<5I", 0, 640, 480, 32, 1)))
                        base = struct.pack("<5IB", 0, 0, 0, 480, 640, 0)
                        fill = struct.pack("<BIHBiii", 1, 0x194E78, 8, 0, 0, 0, 0)
                        stream.sendall(message(302, base + fill))
                        record("spice_surfaces", "640x480")
                    elif channel == 3:
                        stream.sendall(message(101, struct.pack("<H", 0)))
                    while True:
                        kind, size = struct.unpack("<HI", read_exact(stream, 6))
                        if size > 1048576:
                            return
                        body = read_exact(stream, size)
                        if channel == 1 and kind == 104:  # MAIN_ATTACH_CHANNELS
                            stream.sendall(message(104, struct.pack("<I4B", 2, 2, 0, 3, 0)))
                        elif channel == 3 and kind in (101, 102):
                            record("spice_keys", struct.unpack("<I", body)[0])
            except (EOFError, OSError, ssl.SSLError):
                pass  # Normal when the embedded console is closed or switched.
            except Exception as error:
                record("failures", "SPICE fixture protocol error: " + type(error).__name__)

    class Server(socketserver.ThreadingTCPServer):
        daemon_threads = True

    server = Server(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return {"host": HOST, "tls-port": 61000, "password": PASSWORD,
            "host-subject": "CN=localhost", "ca": cert.read_text().replace("\n", "\\n"),
            "proxy": "http://127.0.0.1:" + str(server.server_address[1])}
