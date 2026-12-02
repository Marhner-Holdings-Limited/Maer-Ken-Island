#!/usr/bin/env python3
"""Local HTTP contract test. Never connects to a public server."""
import argparse
import json
import pathlib
import socket
import subprocess
import struct
import tempfile
import time
import urllib.request
import urllib.error

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = ROOT / "target/debug/maer-gateway"

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--terrain", type=pathlib.Path, help="MKIE export from the island server")
args = parser.parse_args()


def coastal_route(path):
    raw = path.read_bytes()
    magic, version, rows, cols, _ = struct.unpack_from("<4sHIIf", raw)
    assert (magic, version, len(raw)) == (b"MKIE", 1, 18 + 5 * rows * cols)
    land = raw[18 + 4 * rows * cols:]
    # Find a founding patch with a short walk due east to the coast.
    for y in range(2, rows - 2):
        for sea_x in range(5, cols):
            x = sea_x - 3
            if not land[y * cols + sea_x] and all(
                land[r * cols + x - 2:r * cols + x + 3] == b"\x01" * 5
                for r in range(y - 2, y + 3)
            ):
                return y - 2, x - 2, y, list(range(x + 1, sea_x + 1))
    raise ValueError("No 5×5 founding patch with an eastern coast three steps from spawn")


with tempfile.TemporaryDirectory() as tmp:
    db = pathlib.Path(tmp) / "world.sqlite"
    base = [str(BIN), str(db), "10000", "1000"]
    terrain = pathlib.Path(tmp) / "terrain.bin"
    subprocess.check_call([str(ROOT / "target/debug/maer-world"), str(db), "10000", "1000", "status"], stdout=subprocess.DEVNULL)
    if args.terrain:
        terrain = args.terrain
        row, col, y, route = coastal_route(terrain)
    else:
        heights = [50.0] * 64
        land = bytearray([1] * 64)
        heights[3 * 8 + 7] = -50.0
        land[3 * 8 + 7] = 0
        terrain.write_bytes(struct.pack("<4sHIIf", b"MKIE", 1, 8, 8, 100.0) + struct.pack("<64f", *heights) + bytes(land))
        row, col, y, route = 1, 1, 3, [4, 5, 6, 7]
    sea_x = route[-1]
    land_position = {"x": route[-2], "y": y}
    subprocess.check_call([str(ROOT / "target/debug/maer-terrain-overlay"), str(db), "10000", "1000", str(terrain), str(row), str(col)], stdout=subprocess.DEVNULL)
    a = subprocess.check_output(base + ["provision", "owner-a", "alice"], text=True).strip()
    b = subprocess.check_output(base + ["provision", "owner-b", "bob"], text=True).strip()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]

    def req(path, token=None, data=None):
        headers = {}
        if token:
            headers["Authorization"] = "Bearer " + token
        if data is not None:
            headers["Content-Type"] = "application/json"
            data = json.dumps(data).encode()
        request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", data, headers)
        try:
            with urllib.request.urlopen(request, timeout=3) as response:
                return response.status, json.load(response)
        except urllib.error.HTTPError as err:
            return err.code, None

    def start():
        proc = subprocess.Popen(base + ["serve", str(port)], stdout=subprocess.DEVNULL)
        for _ in range(60):
            try:
                if req("/health")[0] == 200:
                    return proc
            except OSError:
                pass
            if proc.poll() is not None:
                raise RuntimeError("gateway exited")
            time.sleep(.05)
        proc.terminate()
        proc.wait(timeout=5)
        raise RuntimeError("gateway failed to start")

    def act(token, command_id, action, **fields):
        return req("/v1/actions", token, {"command_id": command_id, "action": {"action": action, **fields}})[0]

    proc = start()
    try:
        assert req("/v1/me")[0] == 401
        assert req("/v1/me", a)[1]["balance"] == 1000
        terrain_view = req("/v1/me", a)[1]["terrain"]
        assert (terrain_view["origin_row"], terrain_view["origin_col"]) == (row, col)
        assert act(a, "1", "post_job", job="survey", reward=300) == 200
        assert req("/v1/me", b)[1]["open_jobs"][0]["id"] == "survey"
        assert act(b, "1", "claim_job", job="survey") == 200
        assert act(b, "2", "settle_job", job="survey") == 403
        assert act(a, "2", "settle_job", job="survey") == 200
        assert act(a, "2", "settle_job", job="survey") == 200
        assert act(a, "3", "transfer", **{"from":"bob","to":"alice","amount":1}) == 400
        assert req("/v1/me", a)[1]["balance"] == 700
        assert req("/v1/me", b)[1]["balance"] == 1300
        for x in route:
            assert act(a, f"move-{x}", "move", position={"x": x, "y": y}) == 200
        assert req("/v1/me", a)[1]["physical"]["position"] == {"x": sea_x, "y": y}
        assert act(a, "claim-sea", "buy_land") == 409
        assert act(a, "return-land", "move", position=land_position) == 200
        assert act(a, "harvest", "harvest", resource="timber", amount=1) == 403
        assert act(a, "buy-land", "buy_land") == 200
        assert act(a, "build", "build") == 409
        view = req("/v1/me",a)[1]
        assert view["balance"] == 500
        assert view["physical"]["position"] == land_position
        assert len(view["parcels"]) == 1
        assert view["parcels"][0]["position"] == land_position
        assert view["parcels"][0]["owner"] == "alice"
        assert view["physical"]["inventory"] == {"timber":0,"stone":0}
    finally:
        proc.terminate()
        proc.wait(timeout=5)
    proc = start()
    try:
        view = req("/v1/me",b)[1]
        assert view["balance"] == 1300
        alice = req("/v1/me",a)[1]
        assert alice["balance"] == 500
        for field in ("terrain_digest", "origin_row", "origin_col", "cell_size_m"):
            assert alice["terrain"][field] == terrain_view[field]
        assert alice["physical"]["position"] == land_position
        assert alice["parcels"][0]["owner"] == "alice"
        subprocess.check_call(base + ["revoke", "bob"], stdout=subprocess.DEVNULL)
        assert req("/v1/me", b)[0] == 401
        assert req("/v1/me", a)[0] == 200
    finally:
        proc.terminate()
        proc.wait(timeout=5)
print("PASS: authenticated agents, jobs, canonical terrain navigation, sea travel, land ownership, restart, revocation")
