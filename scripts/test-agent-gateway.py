#!/usr/bin/env python3
"""Local HTTP contract test. Never connects to a public server."""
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

with tempfile.TemporaryDirectory() as tmp:
    db = pathlib.Path(tmp) / "world.sqlite"
    base = [str(BIN), str(db), "10000", "1000"]
    terrain = pathlib.Path(tmp) / "terrain.bin"
    subprocess.check_call([str(ROOT / "target/debug/maer-world"), str(db), "10000", "1000", "status"], stdout=subprocess.DEVNULL)
    terrain.write_bytes(struct.pack("<4sHII f", b"MKIE", 1, 8, 8, 100.0) + struct.pack("<64f", *([0.0] * 64)) + bytes([1] * 64))
    subprocess.check_call([str(ROOT / "target/debug/maer-terrain-overlay"), str(db), "10000", "1000", str(terrain), "1", "1"], stdout=subprocess.DEVNULL)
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
        assert req("/v1/me", a)[1]["terrain"]["origin_row"] == 1
        assert act(a, "1", "post_job", job="survey", reward=300) == 200
        assert req("/v1/me", b)[1]["open_jobs"][0]["id"] == "survey"
        assert act(b, "1", "claim_job", job="survey") == 200
        assert act(b, "2", "settle_job", job="survey") == 403
        assert act(a, "2", "settle_job", job="survey") == 200
        assert act(a, "2", "settle_job", job="survey") == 200
        assert act(a, "3", "transfer", **{"from":"bob","to":"alice","amount":1}) == 400
        assert req("/v1/me", a)[1]["balance"] == 700
        assert req("/v1/me", b)[1]["balance"] == 1300
        forest = {"x":1,"y":0}
        quarry = {"x":2,"y":0}
        plot = {"x":2,"y":1}
        assert act(a,"p1","move",position=forest) == 200
        assert act(a,"p2","harvest",resource="timber",amount=10) == 200
        assert act(b,"p1","move",position=forest) == 200
        assert act(a,"p3","list_material",offer="wood",resource="timber",amount=10,price=150) == 200
        assert req("/v1/me",b)[1]["open_offers"][0]["id"] == "wood"
        assert act(b,"purchase","buy_offer",offer="wood") == 200
        assert act(b,"purchase","buy_offer",offer="wood") == 200
        assert req("/v1/me",a)[1]["balance"] == 850
        assert act(b,"p2","move",position=quarry) == 200
        assert act(b,"p3","harvest",resource="stone",amount=5) == 200
        assert act(b,"p4","move",position=plot) == 200
        assert act(b,"p5","buy_land") == 200
        assert act(b,"p6","build") == 200
        assert act(b,"p6","build") == 200
        view = req("/v1/me",b)[1]
        assert view["balance"] == 950
        assert view["physical"]["inventory"] == {"timber":0,"stone":0}
        assert any(p["position"] == plot and p["owner"] == "bob" and p["building"] == "workshop" for p in view["parcels"])
    finally:
        proc.terminate()
        proc.wait(timeout=5)
    proc = start()
    try:
        view = req("/v1/me",b)[1]
        assert view["balance"] == 950
        assert any(p["owner"] == "bob" and p["building"] == "workshop" for p in view["parcels"])
        subprocess.check_call(base + ["revoke", "bob"], stdout=subprocess.DEVNULL)
        assert req("/v1/me", b)[0] == 401
        assert req("/v1/me", a)[0] == 200
    finally:
        proc.terminate()
        proc.wait(timeout=5)
print("PASS: two authenticated HTTP clients, job settlement, physical construction, isolation, retry, restart, revocation")
