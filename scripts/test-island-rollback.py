#!/usr/bin/env python3
"""Roll a real island back past admissions and a ledger cutover, keep the newer
gateway database, and prove that the two can be brought back into step."""
import importlib.util
import json
import os
from contextlib import ExitStack
from pathlib import Path
import secrets
import struct
import subprocess
import tempfile
import time
from urllib.request import ProxyHandler, Request, build_opener

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("participants", HERE / "test-participant-island.py")
shared = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shared)
Client, GatewayError, IslandWorldClient = (
    shared.Client, shared.GatewayError, shared.IslandWorldClient)
ISLAND = shared.ROOT / "target/release/island"
SCENARIO = shared.SCENARIO
CUTOVER_CENTS = 100_000


def refused(status, call):
    try:
        call()
    except GatewayError as error:
        assert error.status == status, (error.status, str(error))
        return str(error)
    raise AssertionError(f"accepted; expected HTTP {status}")


def main():
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        root = Path(tmp)
        control = secrets.token_hex(32)
        port = shared.free_port()
        snapshots, log = root / "snapshots", root / "events"

        def start_island(scope, *extra):
            origin, _ = shared.serve(scope, [
                ISLAND, "serve", "--scenario", SCENARIO, "--speed", "600",
                "--bind", f"127.0.0.1:{port}", "--data-dir", root / "people",
                "--snapshot-dir", snapshots, "--log", log, "--autosave", "60", *extra],
                port, ISLAND_CONTROL_TOKEN=control)
            return IslandWorldClient(origin, control)

        first = stack.enter_context(ExitStack())
        operator = start_island(first)
        request = Request(f"http://127.0.0.1:{port}/api/elevation.bin",
                          headers={"Authorization": "Bearer " + control})
        with build_opener(ProxyHandler({})).open(request, timeout=15) as reply:
            raw = reply.read()
        terrain = root / "terrain.bin"
        terrain.write_bytes(raw)
        _, _, rows, cols, _ = struct.unpack_from("<4sHIIf", raw)
        land = raw[18 + 4 * rows * cols:]
        row, col = next((r, c) for r in range(2, rows - 2) for c in range(2, cols - 2)
                        if all(land[i * cols + c - 2:i * cols + c + 3] == bytes([1]) * 5
                               for i in range(r - 2, r + 3)))
        db = [root / "world.sqlite", "10000", "1000"]
        gateway = [shared.BIN / "maer-gateway", *db]
        subprocess.check_output([shared.BIN / "maer-world", *db, "status"])
        subprocess.check_output([shared.BIN / "maer-terrain-overlay", *db, terrain,
                                 str(row - 2), str(col - 2)])
        digest = operator._request("/api/world/operator")["scenario_digest"]
        config = dict(MAER_ISLAND_PORT=str(port), ISLAND_CONTROL_TOKEN=control,
                      MAER_SCENARIO_DIGEST=digest)

        def run(*args):
            return subprocess.run([*gateway, *args], env={**os.environ, **config},
                                  capture_output=True, text=True, timeout=180)

        def ok(*args):
            result = run(*args)
            assert result.returncode == 0, result.stderr
            return result.stdout.strip()

        def admit(account, sex):
            result = shared.outcome(operator, operator.admit_embodiment(dict(
                account_id=account, provider_kind="external.llm-v1",
                fallback_policy="SafeSurvival",
                # IDs come from names, so sharing one makes them depend on order.
                human=dict(name="Carol" if account == "carol" else "Sam", biological_sex=sex,
                           birth_timestamp="1998-04-01T00:00:00Z", age_years=26,
                           height_cm=168, build="Average", hair_color="Black",
                           eye_color="Brown", skin_tone="Medium",
                           location={"IslandCell": dict(row=row, col=col)},
                           birthplace_here=True, birth_latitude=0, birth_longitude=0))))
            assert result["state"] == "created", result
            return result["agent_id"]

        def bodies():
            return {b["account_id"]: b
                    for b in operator._request("/api/world/operator")["embodiments"]}

        # Carol is here before the save. Everything after it will be undone.
        ids = {"carol": admit("carol", "Female")}
        carol = ok("issue-participant", "carol", ids["carol"])
        queued = operator._post_json("/api/control", {"command": "snapshot"})
        for _ in range(180):  # a full island takes about half a minute to save
            saved = operator.command_outcome(queued["command"])
            if saved["state"] != "queued":
                break
            time.sleep(1)
        assert saved["state"] == "saved", saved
        [early] = snapshots.glob("island-*.mks")

        ids["alice"] = admit("alice", "Female")
        old_alice = ok("provision", "owner-a", "alice")
        ok("bind-existing", "alice", ids["alice"])
        ledger = json.loads(ok("reconcile", "cutover", digest))
        assert [c["balance_cents"] for c in ledger["citizens"]] == [CUTOVER_CENTS]
        ids["bob"] = admit("bob", "Male")
        bob = ok("issue-participant", "bob", ids["bob"])

        gate = stack.enter_context(ExitStack())
        gate_port = shared.free_port()
        api, _ = shared.serve(gate, [*gateway, "serve", str(gate_port)], gate_port, **config)

        def pay(token, command, to, cents):
            return Client(api, token).society_action(
                command, "transfer_money", to_inhabitant_id=to, cents=cents, memo="drill")

        def applied(receipt):
            result = shared.outcome(operator, receipt)
            assert result["state"] == "intervened", result

        # Exported but not yet on the island: Alice must wait for her money.
        assert "ledger_not_imported" in refused(
            409, lambda: pay(old_alice, "early", ids["bob"], 1))
        applied(operator.reconcile_gateway(ledger))
        applied(pay(old_alice, "first", ids["bob"], 40_000))
        assert json.loads(ok("rollback-status"))["in_step"]
        alice = Client(api, old_alice).rotate_credential()["token"]
        ok("revoke", "carol")
        before = len(operator._request("/api/timeline")["entries"])
        first.close()

        rolled = subprocess.run(
            [ISLAND, "rollback", "--scenario", SCENARIO, "--snapshot-dir", snapshots,
             "--to", early, "--log", log],
            cwd=shared.ROOT, capture_output=True, text=True, timeout=180)
        assert rolled.returncode == 0, rolled.stderr
        print(rolled.stdout, end="", flush=True)
        assert Path(f"{log}.before-rollback-1").is_file()
        assert (snapshots / "latest.mks.before-rollback-1").is_file()

        second = stack.enter_context(ExitStack())
        operator = start_island(second, "--resume")
        assert set(bodies()) == {"carol"}
        assert len(operator._request("/api/timeline")["entries"]) < before
        status = json.loads(ok("rollback-status"))
        assert not status["in_step"]
        assert status["plan"]["missing"] == ["alice", "bob"]
        assert status["plan"]["ledger_to_import"] == "cutover"
        early_repair = run("rollback-repair")
        assert early_repair.returncode and "alice, bob" in early_repair.stderr
        # Carol's revocation came after the save, and still holds.
        refused(401, lambda: Client(api, carol).me())
        for _ in range(60):
            if bodies()["carol"]["state"] == "Revoked":
                break
            time.sleep(.5)
        else:
            raise AssertionError("the rollback gave a revoked account control again")
        refused(403, lambda: pay(bob, "nobody", ids["carol"], 1))

        # Admitted again in the other order, so their old IDs cannot be trusted.
        old_ids = dict(ids)
        ids["bob"], ids["alice"] = admit("bob", "Male"), admit("alice", "Female")
        print(f"IDs before {old_ids} and after {ids}", flush=True)
        assert (ids["alice"], ids["bob"]) == (old_ids["bob"], old_ids["alice"]), "no swap"
        for token in (alice, bob):
            refused(403, lambda: pay(token, "unlinked", ids["carol"], 1))
        repaired = json.loads(ok("rollback-repair"))["repaired"]
        assert repaired["relink"] == ["alice", "bob"], repaired
        assert json.loads(ok("rollback-status"))["in_step"]
        for token, name in ((alice, "alice"), (bob, "bob")):
            assert Client(api, token).me()["inhabitant_id"] == ids[name]
        for token in (old_alice, carol):
            refused(401, lambda: Client(api, token).me())
        # Her whole balance is back, once, and her earlier payment is undone.
        applied(pay(alice, "all", ids["bob"], CUTOVER_CENTS))
        ok("rollback-repair")
        again = shared.outcome(operator, pay(alice, "more", ids["bob"], CUTOVER_CENTS))
        assert again["state"] == "refused", again
        second.close()

        # The log that was kept still tells the whole story from the start.
        saved = subprocess.check_output(
            [ISLAND, "inspect", "--snapshot", snapshots / "latest.mks", "--scenario", SCENARIO],
            cwd=shared.ROOT, text=True, timeout=180)
        field = lambda text, name: next(
            line.split()[1] for line in text.splitlines() if line.split()[:1] == [name])
        replayed = subprocess.check_output(
            [ISLAND, "replay", "--scenario", SCENARIO, "--log", log,
             "--until", field(saved, "tick")], cwd=shared.ROOT, text=True, timeout=300)
        assert field(replayed, "digest") == field(saved, "digest")
        print("Rolled back, repaired, and the kept log replays to the same island")


if __name__ == "__main__":
    main()
