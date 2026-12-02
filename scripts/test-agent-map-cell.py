#!/usr/bin/env python3
"""Anonymous map cell projection alongside authenticated land purchase."""
import json
from pathlib import Path
import runpy
from urllib.error import HTTPError
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parent.parent
world = runpy.run_path(str(ROOT / "scripts/test-agent-sdk.py"))["world"]

with world() as (origin, (alice, _)):
    def cell(x, y):
        try:
            with urlopen(f"{origin}/v1/map/cell?x={x}&y={y}", timeout=3) as response:
                assert response.headers["Cache-Control"] == "no-store"
                return response.status, json.load(response)
        except HTTPError as error:
            with error:
                return error.code, None

    before = {
        "position": {"x": 2, "y": 2}, "land": True,
        "claimed": False, "structure": None,
    }
    assert cell(2, 2) == (200, before)
    alice.action("claim-land", "buy_land")
    assert cell(2, 2) == (200, {**before, "claimed": True})
    assert cell(5, 2)[0] == 404
    assert cell(-1, 2)[0] == 400
    assert cell("2&owner=alice", 2)[0] == 400

print("PASS: anonymous current cell projection, input checks and private-field exclusion")
