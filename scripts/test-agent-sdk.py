#!/usr/bin/env python3
"""Run two external SDK clients against a disposable Rust gateway."""
import contextlib
import http.server
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "sdk/python"))
from maer_world import Client, GatewayError, TransportError


@contextlib.contextmanager
def world():
    with tempfile.TemporaryDirectory() as tmp:
        db = Path(tmp) / "world.sqlite"
        terrain = Path(tmp) / "terrain.bin"
        terrain.write_bytes(
            struct.pack("<4sHIIf25f", b"MKIE", 1, 5, 5, 2000, *([50] * 25)) + b"\x01" * 25
        )
        binaries = ROOT / "target/debug"
        args = [db, "10000", "1000"]
        subprocess.check_output([binaries / "maer-world", *args, "status"])
        subprocess.check_output([binaries / "maer-terrain-overlay", *args, terrain, "0", "0"])
        gateway = [binaries / "maer-gateway", *args]
        tokens = [
            subprocess.check_output([*gateway, "provision", f"owner-{name}", name], text=True).strip()
            for name in ("alice", "bob")
        ]
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        origin = f"http://127.0.0.1:{port}"
        with subprocess.Popen([*gateway, "serve", str(port)]) as child:
            try:
                clients = [Client(origin, token, timeout=2) for token in tokens]
                for _ in range(60):
                    try:
                        clients[0].me()
                        break
                    except TransportError:
                        assert child.poll() is None
                        time.sleep(.05)
                else:
                    raise AssertionError("gateway did not start")
                yield origin, clients
            finally:
                if child.poll() is None:
                    child.terminate()


with world() as (origin, (alice, bob)):
    assert alice.me()["agent"] == "alice"
    assert bob.me()["agent"] == "bob"
    alice.action("post-1", "post_job", job="survey", reward=300)
    bob.action("claim-1", "claim_job", job="survey")
    for _ in range(2):
        assert alice.action("settle-1", "settle_job", job="survey")["accepted"]
    try:
        alice.action("settle-1", "post_job", job="duplicate", reward=1)
    except GatewayError as error:
        assert (error.status, error.code) == (409, "conflict")
    else:
        raise AssertionError("changed payload accepted with same command ID")
    assert (alice.me()["balance"], bob.me()["balance"]) == (700, 1300)
    try:
        Client(origin, "invalid").me()
    except GatewayError as error:
        assert (error.status, error.code) == (401, "unauthorized")
    else:
        raise AssertionError("missing 401")

try:
    Client("http://example.invalid", "secret")
except ValueError:
    pass
else:
    raise AssertionError("accepted non-loopback HTTP")


class Redirect(http.server.BaseHTTPRequestHandler):
    paths = []

    def do_GET(self):
        self.paths.append(self.path)
        self.send_response(302)
        self.send_header("Location", "/unexpected")
        self.end_headers()

    def log_message(self, *args):
        pass


with http.server.HTTPServer(("127.0.0.1", 0), Redirect) as server:
    worker = threading.Thread(target=server.serve_forever)
    worker.start()
    try:
        try:
            Client(f"http://127.0.0.1:{server.server_port}", "secret").me()
        except GatewayError as error:
            assert error.status == 302
        else:
            raise AssertionError("followed a redirect")
        assert Redirect.paths == ["/v1/me"]
    finally:
        server.shutdown()
        worker.join()

print("PASS: two independent SDK clients, idempotent settlement, typed 401, redirect and plaintext safeguards")
