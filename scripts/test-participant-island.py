#!/usr/bin/env python3
"""Exercise two independent participants against a disposable regional server."""
import asyncio
from contextlib import ExitStack, closing
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time
from urllib.request import Request, build_opener, ProxyHandler

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "sdk/python"))
from maer_world import Client, GatewayError, IslandWorldClient

BIN = ROOT / "target/debug"
SCENARIO = ROOT / "fixtures/island/default_scenario.json"


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def stop(process):
    if process.poll() is not None:
        return
    process.terminate()
    try:
        process.wait(timeout=180)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()


def serve(stack, args, port, **env):
    process = subprocess.Popen(args, cwd=ROOT, env={**os.environ, **env},
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    stack.callback(stop, process)
    for _ in range(600):
        if process.poll() is not None:
            raise RuntimeError(f"{args[0]} exited during startup")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=1):
                return f"http://127.0.0.1:{port}", process
        except OSError:
            time.sleep(.25)
    raise TimeoutError("server startup")


def outcome(operator, receipt):
    for _ in range(100):
        time.sleep(.25)
        result = operator.command_outcome(receipt["command"])
        if result["state"] != "queued":
            return result
    raise TimeoutError("command still queued")


async def mcp_disconnect(origin, token_file):
    params = StdioServerParameters(command=sys.executable,
        args=["-B", str(ROOT / "sdk/python/maer_mcp.py")],
        env={"MAER_GATEWAY_ORIGIN": origin, "MAER_TOKEN_FILE": str(token_file),
             "MAER_CLOSED_ALPHA": "1"})
    async with asyncio.timeout(25), stdio_client(params) as (read, write):
        async with ClientSession(read, write) as client:
            await client.initialize()
            response = await client.call_tool("maer_lifecycle",
                {"command_id": "bob-leave", "action": "disconnect"})
            assert not response.is_error, response.content
            receipt = response.structured_content
            check = await client.call_tool("maer_outcome", {
                "command": receipt["command"], "receipt": receipt["receipt"]})
            assert not check.is_error
            assert check.structured_content["state"] in ("queued", "intervened")
            return receipt


async def measure(api, alice, bob_file, bob_id, spectator, island_pid):
    """Measure sustained authenticated reads with one independent client per path."""
    params = StdioServerParameters(command=sys.executable,
        args=["-B", str(ROOT / "sdk/python/maer_mcp.py")],
        env={"MAER_GATEWAY_ORIGIN": api, "MAER_TOKEN_FILE": str(bob_file),
             "MAER_CLOSED_ALPHA": "1"})
    ticks = []

    async def sample(name, call):
        delays = []
        for i in range(60):
            await asyncio.sleep(max(0, start + i * .25 - time.monotonic()))
            before = time.monotonic()
            reply = await call()
            delays.append((time.monotonic() - before) * 1000)
            if name == "spectator":
                assert reply["read_only"] and "account_id" not in json.dumps(reply)
                ticks.append(reply["clock"]["tick"])
            elif name == "mcp":
                assert not reply.is_error and reply.structured_content["inhabitant_id"] == bob_id
            else:
                assert reply["agent"] == "alice"
        delays.sort()
        return name, {"completed": len(delays), "p50_ms": round(delays[29], 3),
                      "p95_ms": round(delays[56], 3), "max_ms": round(delays[-1], 3)}

    async with asyncio.timeout(60), stdio_client(params) as (read, write):
        async with ClientSession(read, write) as client:
            await client.initialize()
            start = time.monotonic()
            results = dict(await asyncio.gather(
                sample("rest", lambda: asyncio.to_thread(alice.me)),
                sample("mcp", lambda: client.call_tool("maer_me", {})),
                sample("spectator", lambda: asyncio.to_thread(spectator.public_world))))
            await asyncio.sleep(max(0, start + 15 - time.monotonic()))
            elapsed = time.monotonic() - start
    assert ticks == sorted(ticks) and ticks[-1] > ticks[0]
    status = Path(f"/proc/{island_pid}/status").read_text()
    peak = next(int(s.split()[1]) for s in status.splitlines() if s.startswith("VmHWM:"))
    return dict(paths=results, elapsed_seconds=round(elapsed, 3),
                completed_per_second=round(180 / elapsed, 3),
                observed_tick_delta=ticks[-1]-ticks[0], island_peak_kib=peak)


async def measure_mixed(api, alice, bob_file, ids, spectator, operator):
    """Run reads and paired canonical transfers under the default peer budget."""
    params = StdioServerParameters(
        command=sys.executable, args=["-B", str(ROOT / "sdk/python/maer_mcp.py")],
        env={"MAER_GATEWAY_ORIGIN": api, "MAER_TOKEN_FILE": str(bob_file),
             "MAER_CLOSED_ALPHA": "1"},
    )
    ticks = []
    payments = [asyncio.Event() for _ in range(15)]

    async def scheduled(count, interval, call, prerequisites=None):
        delays = []
        for i in range(count):
            await asyncio.sleep(max(0, start + i * interval - time.monotonic()))
            if prerequisites is not None:
                await prerequisites[i].wait()
            before = time.monotonic()
            await call(i)
            delays.append((time.monotonic() - before) * 1000)
        delays.sort()
        return {"completed": count, "p50_ms": round(delays[(count - 1) // 2], 3),
                "p95_ms": round(delays[(95 * count + 99) // 100 - 1], 3),
                "max_ms": round(delays[-1], 3)}

    async with asyncio.timeout(210), stdio_client(params) as (read, write):
        async with ClientSession(read, write) as client:
            await client.initialize()

            async def mcp(tool, fields):
                reply = await client.call_tool(tool, fields)
                assert not reply.is_error, f"MCP {tool} failed"
                return reply.structured_content

            async def alice_read(_):
                assert (await asyncio.to_thread(alice.me))["inhabitant_id"] == ids["alice"]

            async def bob_read(_):
                assert (await mcp("maer_me", {}))["inhabitant_id"] == ids["bob"]

            async def public_read(_):
                projection = await asyncio.to_thread(spectator.public_world)
                assert projection["read_only"] and "account_id" not in json.dumps(projection)
                ticks.append(projection["clock"]["tick"])

            async def applied(receipt, check):
                for _ in range(4):
                    await asyncio.sleep(.5)
                    state = (await check())["state"]
                    if state != "queued":
                        if state != "intervened":
                            outcome = await asyncio.to_thread(
                                operator.command_outcome, receipt["command"])
                            raise AssertionError(f"{receipt['command_id']}: {outcome}")

                        return
                raise TimeoutError("mixed traffic command did not apply")

            async def rest_transfer(i):
                receipt = await asyncio.to_thread(
                    alice.society_action, f"load-pay-{i}", "transfer_money",
                    to_inhabitant_id=ids["bob"], cents=1, memo="capacity drill")
                await applied(receipt, lambda: asyncio.to_thread(
                    alice.participant_outcome, receipt["command"], receipt["receipt"]))
                payments[i].set()

            async def mcp_transfer(i):
                receipt = await mcp("maer_society_action", {
                    "command_id": f"load-return-{i}", "action": "transfer_money",
                    "fields": {"to_inhabitant_id": ids["alice"], "cents": 1,
                               "memo": "capacity drill"},
                })
                await applied(receipt, lambda: mcp("maer_outcome", {
                    "command": receipt["command"], "receipt": receipt["receipt"]}))

            start = time.monotonic()
            names = ("rest_read", "mcp_read", "spectator_read", "rest_transfer", "mcp_transfer")
            results = await asyncio.gather(
                scheduled(90, 2, alice_read), scheduled(90, 2, bob_read),
                scheduled(90, 2, public_read), scheduled(15, 12, rest_transfer),
                scheduled(15, 12, mcp_transfer, payments),
            )
            elapsed = time.monotonic() - start
    assert ticks == sorted(ticks) and ticks[-1] > ticks[0]
    return {"paths": dict(zip(names, results)), "elapsed_seconds": round(elapsed, 3),
            "observed_tick_delta": ticks[-1] - ticks[0]}


def main():
    with tempfile.TemporaryDirectory() as tmp, ExitStack() as stack:
        root = Path(tmp)
        control = secrets.token_hex(32)
        read_token = secrets.token_hex(32)
        port = free_port()
        world = stack.enter_context(ExitStack())
        origin, island_process = serve(world, [ROOT / "target/release/island", "serve", "--scenario",
            SCENARIO, "--speed", "600", "--bind", f"127.0.0.1:{port}",
            "--data-dir", root / "people", "--snapshot-dir", root / "snapshots",
            "--log", root / "events", "--autosave", "60"], port, ISLAND_CONTROL_TOKEN=control,
            ISLAND_READ_TOKEN=read_token)
        operator = IslandWorldClient(origin, control)
        request = Request(origin + "/api/elevation.bin", headers={"Authorization": "Bearer " + control})
        with build_opener(ProxyHandler({})).open(request, timeout=15) as reply:
            raw = reply.read()
        terrain = root / "terrain.bin"
        terrain.write_bytes(raw)
        magic, version, rows, cols, _ = struct.unpack_from("<4sHIIf", raw)
        assert (magic, version) == (b"MKIE", 1)
        land = raw[18 + 4 * rows * cols:]
        row, col = next((r, c) for r in range(2, rows-2) for c in range(2, cols-2)
                        if all(land[i*cols+c-2:i*cols+c+3] == bytes([1])*5
                               for i in range(r-2, r+3)))
        db = [root / "world.sqlite", "10000", "1000"]
        gateway = [BIN / "maer-gateway", *db]
        subprocess.check_output([BIN / "maer-world", *db, "status"])
        subprocess.check_output([BIN / "maer-terrain-overlay", *db, terrain,
                                 str(row-2), str(col-2)])
        digest = operator._request("/api/world/operator")["scenario_digest"]
        assert len(digest) == 64 and int(digest, 16)
        assert "scenario_digest" not in IslandWorldClient(origin, read_token).public_world()
        config = dict(MAER_ISLAND_PORT=str(port), ISLAND_CONTROL_TOKEN=control,
                      MAER_SCENARIO_DIGEST=digest)
        tokens, ids = {}, {}
        for account, sex in [("alice", "Female"), ("bob", "Male")]:
            receipt = operator.admit_embodiment(dict(account_id=account,
                provider_kind="external.llm-v1", fallback_policy="SafeSurvival",
                human=dict(name=account.title(), biological_sex=sex,
                    birth_timestamp="1998-04-01T00:00:00Z", age_years=26,
                    height_cm=168, build="Average", hair_color="Black", eye_color="Brown",
                    skin_tone="Medium", location={"IslandCell": dict(row=row, col=col)},
                    birthplace_here=True, birth_latitude=0, birth_longitude=0)))
            result = outcome(operator, receipt)
            assert result["state"] == "created", result
            ids[account] = result["agent_id"]
            if account == "alice":
                # Migrate one existing citizen and freeze the old ledger.
                tokens[account] = subprocess.check_output(
                    [*gateway, "provision", "owner-a", account], text=True).strip()
                subprocess.check_call([*gateway, "bind-existing", account, ids[account]],
                                      env={**os.environ, **config})
                export = [*gateway, "reconcile", "cutover", digest]
                ledger = json.loads(subprocess.check_output(export))
                assert ledger == json.loads(subprocess.check_output(export))
                assert len(ledger["citizens"]) == 1
                assert outcome(operator, operator.reconcile_gateway(ledger))["state"] == "intervened"
            else:
                # A misconfigured gateway must fail before persisting a credential.
                wrong = ("0" if digest[0] != "0" else "1") + digest[1:]
                denied = subprocess.run(
                    [*gateway, "issue-participant", account, ids[account]],
                    env={**os.environ, **config, "MAER_SCENARIO_DIGEST": wrong},
                    capture_output=True)
                assert denied.returncode != 0 and not denied.stdout
                # New participants receive credentials without a prototype balance.
                tokens[account] = subprocess.check_output(
                    [*gateway, "issue-participant", account, ids[account]],
                    env={**os.environ, **config}, text=True).strip()
        assert ids["alice"] != ids["bob"]
        participant_port = free_port()
        participants = stack.enter_context(ExitStack())
        api, _ = serve(participants, [*gateway, "serve", str(participant_port)], participant_port,
                    **config)
        alice = Client(api, tokens["alice"])
        bob = Client(api, tokens["bob"])
        assert alice.me()["inhabitant_id"] == ids["alice"]
        assert bob.me()["inhabitant_id"] == ids["bob"]
        for forbidden in [
            lambda: alice.embodiment_lifecycle("impersonate", "disconnect", account_id="bob"),
            lambda: alice.social_action("forged", "withdraw_consent", target_id=ids["alice"],
                                        actor_id=ids["bob"]),
        ]:
            try:
                forbidden()
            except GatewayError as err:
                assert err.status in (400, 403)
            else:
                raise AssertionError("cross-account command accepted")
        def applied(owner, receipt):
            assert receipt["state"] == "queued"
            result = outcome(operator, receipt)
            assert result["state"] == "intervened", result
            status = owner.participant_outcome(receipt["command"], receipt["receipt"])
            assert status == {"command": receipt["command"], "state": "intervened"}
            if receipt["command_id"] == "pay":
                try:
                    bob.participant_outcome(receipt["command"], receipt["receipt"])
                except GatewayError as err:
                    assert err.status == 404
                else:
                    raise AssertionError("another account read the result")
            print(receipt["command_id"], result["state"], flush=True)
        rotated = alice.rotate_credential()["token"]
        assert alice.me()["inhabitant_id"] == ids["alice"]
        try:
            Client(api, tokens["alice"]).embodiment_lifecycle("old", "disconnect")
        except GatewayError as err:
            assert err.status == 401
        else:
            raise AssertionError("rotated credential was accepted")
        applied(alice, alice.society_action("pay", "transfer_money", to_inhabitant_id=ids["bob"],
                                     cents=100, memo="trade"))
        applied(bob, bob.society_action("repay", "transfer_money", to_inhabitant_id=ids["alice"],
                                   cents=100, memo="return"))
        applied(alice, alice.social_action("court", "propose_courtship", target_id=ids["bob"]))
        applied(bob, bob.social_action("decline", "respond_consent", target_id=ids["alice"], accept=False))
        applied(alice, alice.timed_action("walk", "travel_land", dest_row=row+1, dest_col=col))
        token_file = root / "bob.token"
        token_file.write_text(tokens["bob"])
        applied(bob, asyncio.run(mcp_disconnect(api, token_file)))
        applied(bob, bob.embodiment_lifecycle("return", "reconnect"))

        # A burst of invalid commands must consume Alice's account budget,
        # without consuming Bob's. Stay below the shared loopback IP limit.
        for i in range(50):
            try:
                alice.embodiment_lifecycle(f"cross-{i}", "disconnect", account_id="bob")
            except GatewayError as err:
                if err.status == 429:
                    break
                assert err.status == 400
            else:
                raise AssertionError("cross-account command accepted")
        else:
            raise AssertionError("account burst was never limited")
        applied(bob, bob.embodiment_lifecycle("still-active", "disconnect"))

        # Stop intake and finish the island checkpoint, then copy both stores
        # while neither original service can write.
        participants.close()
        world.close()
        snapshot = root / "snapshots/latest.mks"
        assert snapshot.is_file(), "island shutdown did not save a checkpoint"
        restored_snapshots = root / "restored-snapshots"
        restored_snapshots.mkdir()
        shutil.copyfile(snapshot, restored_snapshots / snapshot.name)
        backup = root / "restored.sqlite"
        with closing(sqlite3.connect(db[0])) as source, closing(sqlite3.connect(backup)) as dest:
            source.backup(dest)
        speed = "120" if sys.argv[1:] == ["--benchmark-mixed"] else "600"
        origin, island_process = serve(stack, [ROOT / "target/release/island", "serve", "--scenario",
            SCENARIO, "--resume", "--speed", speed, "--bind", f"127.0.0.1:{port}",
            "--data-dir", root / "people", "--snapshot-dir", restored_snapshots,
            "--log", root / "events-restored", "--autosave", "60"], port,
            ISLAND_CONTROL_TOKEN=control, ISLAND_READ_TOKEN=read_token)
        operator = IslandWorldClient(origin, control)
        recovered = operator._request("/api/world/operator")
        assert {b["account_id"]: b["inhabitant_id"] for b in recovered["embodiments"]} == ids
        restore_port = free_port()
        recovery = stack.enter_context(ExitStack())
        restored, _ = serve(recovery, [gateway[0], backup, *db[1:], "serve", str(restore_port)],
                         restore_port, **config)
        assert Client(restored, rotated).me()["inhabitant_id"] == ids["alice"]
        try:
            Client(restored, tokens["alice"]).me()
        except GatewayError as err:
            assert err.status == 401
        else:
            raise AssertionError("old token revived on restore")
        restored_bob = Client(restored, tokens["bob"])
        applied(restored_bob, restored_bob.embodiment_lifecycle("restored", "reconnect"))
        # A delayed retry from the old MCP session must not undo the reconnect.
        for action in ("disconnect", "revoke"):
            duplicate = restored_bob.embodiment_lifecycle("bob-leave", action)
            result = outcome(operator, duplicate)
            assert result["state"] == "refused", "reused lifecycle ID was applied"
            status = restored_bob.participant_outcome(duplicate["command"], duplicate["receipt"])
            assert status["state"] == "refused"
        projection = operator._request("/api/world/operator")
        assert next(b for b in projection["embodiments"]
                    if b["account_id"] == "bob")["state"] == "ActiveConnected"
        if sys.argv[1:] == ["--benchmark"]:
            report = asyncio.run(measure(restored, Client(restored, rotated), token_file, ids["bob"],
                                         IslandWorldClient(origin, read_token), island_process.pid))
            print(json.dumps(report, indent=2), flush=True)
        if sys.argv[1:] == ["--benchmark-mixed"]:
            report = asyncio.run(measure_mixed(
                restored, Client(restored, rotated), token_file, ids,
                IslandWorldClient(origin, read_token), operator))
            print("Mixed traffic results " + json.dumps(report), flush=True)
        # Simulate a broken gateway-to-island link without stopping the world.
        recovery.close()
        with ExitStack() as offline, socket.socket() as unreachable:
            unreachable.bind(("127.0.0.1", 0))
            offline_port = free_port()
            isolated, _ = serve(offline, [gateway[0], backup, *db[1:], "serve", str(offline_port)],
                                offline_port, **{**config, "MAER_ISLAND_PORT": str(unreachable.getsockname()[1])})
            offline_bob = Client(isolated, tokens["bob"])
            offline_bob.revoke_credential()
            try:
                offline_bob.me()
            except GatewayError as err:
                assert err.status == 401
            else:
                raise AssertionError("offline revocation failed")
        restart_port = free_port()
        restarted, gateway_process = serve(stack, [gateway[0], backup, *db[1:], "serve", str(restart_port)],
                             restart_port, **config)
        restored_bob = Client(restarted, tokens["bob"])
        try:
            restored_bob.embodiment_lifecycle("revoked", "disconnect")
        except GatewayError as err:
            assert err.status == 401
        else:
            raise AssertionError("revoked token accepted")
        for _ in range(30):
            projection = operator._request("/api/world/operator")
            bindings = {item["account_id"]: item for item in projection["embodiments"]}
            assert bindings["alice"]["state"] == "ActiveConnected"
            assert bindings["bob"]["inhabitant_id"] == ids["bob"]
            if bindings["bob"]["state"] == "Revoked":
                assert not bindings["bob"]["has_pending_intention"]
                break
            time.sleep(.5)
        else:
            raise AssertionError("gateway revocation never reached the island")
        # A second store connection can revoke an active account while serving.
        subprocess.check_call([gateway[0], backup, *db[1:], "revoke", "alice"])
        try:
            Client(restarted, rotated).me()
        except GatewayError as err:
            assert err.status == 401
        else:
            raise AssertionError("operator-revoked token accepted")
        for _ in range(30):
            projection = operator._request("/api/world/operator")
            bindings = {item["account_id"]: item for item in projection["embodiments"]}
            if all(bindings[name]["state"] == "Revoked" for name in ids):
                break
            time.sleep(.5)
        else:
            raise AssertionError("operator revocation never reached the island")
        people = IslandWorldClient(origin, read_token).public_world()["people"]
        for name, actor in ids.items():
            assert bindings[name]["inhabitant_id"] == actor
            assert not bindings[name]["has_pending_intention"]
            assert [p["alive"] for p in people if p["agent_id"] == actor] == [True]
        print("Self-service and operator revocation passed, both inhabitants alive")

        # Kill the island. Its only save predates everything done since the
        # restore, so what it comes back with can only be from the log.
        # No gateway has restarted yet to repeat the revocations.
        logged = [(e["tick"], e["sequence"]) for e in operator._request("/api/timeline")["entries"]]
        assert logged
        island_process.kill()
        island_process.wait(timeout=30)
        gateway_process.kill()
        gateway_process.wait(timeout=30)
        # As if the power had gone during the next write.
        with (root / "events-restored").open("ab") as journal:
            journal.write(b'{"tick":9,"sequ')
        origin, island_process = serve(stack, [ROOT / "target/release/island", "serve", "--scenario",
            SCENARIO, "--resume", "--speed", "600", "--bind", f"127.0.0.1:{port}",
            "--data-dir", root / "people", "--snapshot-dir", restored_snapshots,
            "--log", root / "events-restored"], port,
            ISLAND_CONTROL_TOKEN=control, ISLAND_READ_TOKEN=read_token)
        operator = IslandWorldClient(origin, control)
        assert [(e["tick"], e["sequence"])
                for e in operator._request("/api/timeline")["entries"]] == logged
        states = {b["account_id"]: b for b in operator._request("/api/world/operator")["embodiments"]}
        assert all(states[name]["state"] == "Revoked" and states[name]["inhabitant_id"] == actor
                   for name, actor in ids.items())
        print(f"Killed island recovered {len(logged)} logged commands after its last save")

        # Kill it again and restore the earlier island checkpoint alone
        # against the newer, durable revoked-credential database.
        island_process.kill()
        island_process.wait(timeout=30)
        origin, _ = serve(stack, [ROOT / "target/release/island", "serve", "--scenario",
            SCENARIO, "--resume", "--speed", "600", "--bind", f"127.0.0.1:{port}",
            "--data-dir", root / "people", "--snapshot-dir", restored_snapshots], port,
            ISLAND_CONTROL_TOKEN=control, ISLAND_READ_TOKEN=read_token)
        operator = IslandWorldClient(origin, control)
        crash_port = free_port()
        crash_api, _ = serve(stack, [gateway[0], backup, *db[1:], "serve", str(crash_port)],
                             crash_port, **config)
        for token in (rotated, tokens["bob"]):
            try:
                Client(crash_api, token).me()
            except GatewayError as err:
                assert err.status == 401
            else:
                raise AssertionError("revoked credential survived crash restore")
        for _ in range(60):
            projection = operator._request("/api/world/operator")
            states = {b["account_id"]: b for b in projection["embodiments"]}
            if all(states[name]["state"] == "Revoked" for name in ids):
                assert all(states[name]["inhabitant_id"] == actor for name, actor in ids.items())
                break
            time.sleep(.5)
        else:
            raise AssertionError("crash restore revived island control")
        print("Abrupt restart restored revoked control state")
        replay = [ROOT / "target/release/island", "replay", "--scenario", SCENARIO,
                  "--log", root / "events", "--provenance-json"]
        over_budget = subprocess.run([*replay, "--until", "2", "--tick-budget", "1"],
                                     capture_output=True, timeout=30)
        assert over_budget.returncode and not over_budget.stdout
        assert b"per-call limit of 1 ticks" in over_budget.stderr
        # Treat an existing command ID as a secret and check the rendered output.
        raw = subprocess.check_output(replay, timeout=240,
                                      env={**os.environ, "MAER_OPERATOR_TOKEN": "still-active"})
        assert b"still-active" not in raw
        audit = json.loads(raw)
        assert any(entry["command_id"] == "[REDACTED]" for entry in audit)
        for command_id, name in [("pay", "alice"), ("repay", "bob"), ("walk", "alice"),
                                 ("court", "alice"), ("decline", "bob"), ("bob-leave", "bob")]:
            entries = [entry for entry in audit if entry["command_id"] == command_id]
            assert len(entries) == 1
            assert entries[0]["account_id"] == name
            assert entries[0]["inhabitant_id"] == ids[name]
        print("Replay attributed timed work, money, social and lifecycle actions")


if __name__ == "__main__":
    main()
