#!/usr/bin/env python3
"""Check a live-world backup, then open it as an independent gateway."""
import contextlib
from pathlib import Path
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "sdk/python"))
from maer_world import Client, TransportError

BIN = ROOT / "target/debug"


@contextlib.contextmanager
def gateway(database, token):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    with subprocess.Popen([BIN / "maer-gateway", database, "10000", "1000", "serve", str(port)]) as child:
        try:
            client = Client(f"http://127.0.0.1:{port}", token, timeout=2)
            for _ in range(60):
                try:
                    client.me()
                    break
                except TransportError:
                    assert child.poll() is None
                    time.sleep(.05)
            else:
                raise AssertionError("gateway did not start")
            yield client
        finally:
            if child.poll() is None:
                child.terminate()


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    db, backup, terrain = (root / name for name in ("world.sqlite", "backup.sqlite", "terrain.bin"))
    args = [db, "10000", "1000"]
    terrain.write_bytes(
        struct.pack("<4sHIIf25f", b"MKIE", 1, 5, 5, 2000, *([50.0] * 25)) + b"\x01" * 25
    )
    subprocess.check_output([BIN / "maer-world", *args, "status"])
    subprocess.check_output([BIN / "maer-terrain-overlay", *args, terrain, "0", "0"])
    missing = root / "missing.sqlite"
    refused = subprocess.run(
        [BIN / "maer-world", missing, "10000", "1000", "backup", backup], capture_output=True
    )
    assert refused.returncode != 0 and not missing.exists() and not backup.exists()
    token = subprocess.check_output(
        [BIN / "maer-gateway", *args, "provision", "owner", "citizen"], text=True
    ).strip()
    command = [BIN / "maer-world", *args, "backup", backup]
    with gateway(db, token) as original:
        original.action("land", "buy_land")
        expected = original.me()
        completed = subprocess.run(command, capture_output=True, text=True)
        assert completed.returncode == 0, completed.stderr
        assert stat.S_IMODE(backup.stat().st_mode) == 0o600
        original.action("post-backup", "move", position={"x": 3, "y": 2})
        assert original.me()["physical"]["position"] != expected["physical"]["position"]
        first_backup = backup.read_bytes()
        assert subprocess.run(command, capture_output=True).returncode != 0
        assert backup.read_bytes() == first_backup
        with gateway(backup, token) as restored:
            assert restored.me() == expected
            assert restored.action("land", "buy_land")["accepted"]
            assert restored.me() == expected

print("PASS: live WAL backup, private/no-clobber output, independent restored world and idempotency")
