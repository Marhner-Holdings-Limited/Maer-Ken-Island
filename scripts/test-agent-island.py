#!/usr/bin/env python3
"""Run the original unpopulated island and the agent gateway together."""
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
ISLAND = ROOT / "target/debug/island"

with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    source = ROOT / "fixtures/island/default_scenario.json"
    scenario = json.loads(source.read_bytes())
    scenario["founders_enabled"] = False
    local_scenario = work / "scenario.json"
    local_scenario.write_text(json.dumps(scenario))
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    origin = f"http://127.0.0.1:{port}"
    log_path = work / "island.log"
    with log_path.open("wb") as log, subprocess.Popen(
        [ISLAND, "serve", "--scenario", local_scenario, "--data-dir", work / "state",
         "--bind", f"127.0.0.1:{port}", "--speed", "600"],
        cwd=ROOT, env={**os.environ, "COMPUTER_ACTIONS_ENABLED": "0"},
        stdout=log, stderr=subprocess.STDOUT,
    ) as island:
        try:
            deadline = time.monotonic() + 300
            while time.monotonic() < deadline and island.poll() is None:
                try:
                    with urllib.request.urlopen(origin + "/api/world/humans", timeout=3) as response:
                        roster = json.load(response)
                except OSError:
                    time.sleep(.2)
                    continue
                assert roster["people"] == [], "agent-world scenario spawned simulated humans"
                if roster["tick"] > 0:
                    break
                time.sleep(.2)
            else:
                raise RuntimeError(f"island did not advance:\n{log_path.read_text(errors='replace')}")

            with urllib.request.urlopen(origin + "/api/elevation.bin", timeout=10) as response:
                data = response.read()
            magic, version, rows, cols = struct.unpack_from("<4sHII", data)
            assert (magic, version, rows, cols) == (b"MKIE", 1, 960, 1200)
            terrain = work / "canonical.mkie"
            terrain.write_bytes(data)
            print(f"PASS: original {rows}×{cols} island at tick {roster['tick']}, no simulated humans", flush=True)
            subprocess.run(
                [sys.executable, ROOT / "scripts/test-agent-gateway.py", "--terrain", terrain],
                cwd=ROOT, check=True, timeout=90,
            )
        finally:
            if island.poll() is None:
                island.terminate()
