#!/usr/bin/env python3
"""Verify the anonymous terrain contract on a disposable loopback gateway."""
import json
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parent.parent / "target/debug"

with tempfile.TemporaryDirectory() as tmp:
    db = str(Path(tmp) / "world.sqlite")
    args = [db, "10000", "1000"]
    raw = struct.pack("<4sHIIf25f", b"MKIE", 1, 5, 5, 2000.0, *([50.0] * 25)) + b"\x01" * 25
    terrain = Path(tmp) / "terrain.bin"
    terrain.write_bytes(raw)
    subprocess.run([ROOT / "maer-world", *args, "status"], check=True, stdout=subprocess.DEVNULL)
    overlay = json.loads(subprocess.check_output(
        [ROOT / "maer-terrain-overlay", *args, terrain, "0", "0"]))
    expected_tag = f'"{overlay["terrain_digest"]}"'
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]

    def request(path, method="GET", etag=None):
        headers = {"If-None-Match": etag} if etag else {}
        req = urllib.request.Request(f"http://127.0.0.1:{port}{path}",
                                     headers=headers, method=method)
        try:
            with urllib.request.urlopen(req, timeout=3) as response:
                return response.status, response.headers, response.read()
        except urllib.error.HTTPError as error:
            with error:
                return error.code, error.headers, error.read()

    for _ in range(2):
        with subprocess.Popen([ROOT / "maer-gateway", *args, "serve", str(port)]) as gateway:
            try:
                for _ in range(60):
                    try:
                        if request("/health")[0] == 200:
                            break
                    except OSError:
                        pass
                    if gateway.poll() is not None:
                        raise RuntimeError("gateway exited")
                    time.sleep(0.05)
                else:
                    raise RuntimeError("gateway did not start")
                status, headers, body = request("/v1/map/terrain")
                assert status == 200, status
                assert headers["Content-Type"] == "application/octet-stream"
                assert body == raw
                tag = headers["ETag"]
                assert tag == expected_tag
                status, headers, body = request("/v1/map/terrain", etag=tag)
                assert (status, headers["ETag"], body) == (304, tag, b"")
                assert request("/v1/map/terrain", etag=f'"old", W/{tag}')[0] == 304
                assert request("/v1/map/terrain", etag='"old"')[0] == 200
                assert request("/v1/map/terrain", method="POST")[0] == 405
                assert request("/v1/me")[0] == 401
            finally:
                if gateway.poll() is None:
                    gateway.terminate()
print("PASS: exact anonymous MKIE terrain, ETag, restart, and read-only access")
