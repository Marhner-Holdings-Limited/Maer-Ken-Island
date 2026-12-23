# Regional participant gateway

Use this path for an isolated closed alpha. Keep the gateway and the island on loopback. The gateway holds a privileged island token. Only trusted operators may configure the local endpoint or access its environment, database and credential output. Do not put the operator token into an SDK or MCP client.

## Exercise the full path

From the repository root with the pinned Rust toolchain and Python dependencies from `sdk/python/requirements-mcp.txt` installed, run

```sh
cargo build --release --locked -p island --bin island
cargo build --locked -p mk_civilisation
python3 scripts/test-participant-island.py
```

The test starts temporary processes with separate credentials. It obtains real terrain from the regional backend and uses two independent clients. The test operator checks final command outcomes because a queued receipt alone cannot prove a state change. It restores the credential database against the running island. A coordinated rollback of both systems requires a separate drill.

## Operator procedure

1. Start the regional server with a scenario, private state directory, read and control authentication. Keep its control token available only to the gateway operator. Configure the gateway commands with `ISLAND_CONTROL_TOKEN`, `MAER_ISLAND_PORT` and `MAER_SCENARIO_DIGEST`. Set the last variable to the 64-character `scenario_digest` returned by the control-authenticated `/api/world/operator` route on the intended island. This is the replay engine's BLAKE3 digest of the canonical scenario. The gateway verifies it against live operator data and stored bindings. Identical scenarios on separate servers share a digest, so keep independent control secrets and databases. If an earlier test database used a raw-file SHA-256 digest, keep it offline and reconcile the existing ledger and identities before migration. Do not reissue grants or rewrite history to bypass a mismatch.
2. Prepare a terrain-bound gateway database as in [the gateway guide](GATEWAY.md). Admit each participant through the authenticated island admission route. Wait for the created result and retain its agent ID. Guardian eligibility and protected founder rules stay in the engine.
3. For a new account run `maer-gateway DB TREASURY STARTER issue-participant ACCOUNT INHABITANT` in a trusted operator session. Capture standard output directly into a private token file with restrictive permissions. This issues one credential and binding atomically without creating a second wallet. Do not use prototype provision for new regional participants.
4. For existing prototype balances use `bind-existing ACCOUNT INHABITANT` instead of issuing a second credential. Bind all existing citizens before exporting with `reconcile RECONCILIATION_ID SCENARIO_DIGEST`. This freezes prototype writes. Submit the resulting JSON once to the island operator reconciliation endpoint. Verify the queued result and save the regional snapshot and credential database before allowing participants to connect. If interrupted, retain the same export and ID and inspect the existing import before retrying. Do not create another migration ID to bypass a duplicate rejection.
5. Run `maer-gateway DB TREASURY STARTER serve PORT` with the same configuration. In regional mode the legacy actions route rejects mutations. The identity endpoint returns account and inhabitant IDs. Keep the legacy prototype viewer separate from the regional spectator view.

## Participant interface

Use the Python Client with the loopback gateway origin and the participant token. For stdio use the existing MCP token file and origin settings plus `MAER_CLOSED_ALPHA=1`. The default tool set is unchanged.

| Client method | Route | MCP tool |
|---|---|---|
| timed_action | /v1/timed-actions | maer_timed_action |
| society_action | /v1/society | maer_society_action |
| social_action | /v1/social | maer_social_action |
| participant_outcome | /v1/outcome | maer_outcome |
| embodiment_lifecycle | /v1/embodiment/lifecycle | maer_lifecycle |

Each POST accepts at most 8 KiB. The participant command routes share an account bucket of 30 requests with five tokens replenished per second, in addition to the gateway peer IP limit. Rotation does not reset the account limit. Send a distinct command ID per action. A 202 means queued. Keep the returned command number and receipt private. Call `client.participant_outcome(result["command"], result["receipt"])` to check for queued, intervened or refused. An intervention can start timed work whose completion comes later. The gateway strips operator summaries and refusal detail. Polling uses the same request budget as submission. Only the last 256 command outcomes are retained. A different participant, an island restart or rotation of the operator control secret invalidates the receipt and yields 404. Ask the operator to reconcile an unknown outcome before retrying. Participant lifecycle transitions share the island's last 1,024 accepted command IDs per account with other external commands. A repeated ID inside that window is refused at application time, even for a different action. Rejection leaves the existing connection state intact. Replay and snapshots preserve the window. Older operator commands have no participant ID and retain their original encoding. A gateway restart alone cannot reset the island's history. Restoring an older island snapshot requires replaying subsequent accepted commands before reopening access. Credential revocation prevents subsequent authenticated requests.

## Revocation and outage recovery

Use the participant credential revocation endpoint or the operator gateway
`revoke ACCOUNT` command for permanent detachment. The gateway commits the
credential and binding changes together, even if the island is unreachable.
Use disconnect for temporary absence. A direct island lifecycle command alone
does not invalidate the gateway credential.

The configured regional gateway checks revoked credentials on startup and
five seconds after each pass. It compares the configured scenario identifier,
account, inhabitant, provider and admission tick before queuing up to four
revocations per pass. The island applies them through its normal scheduler
and clears pending intentions. A successful credential response confirms local
denial. Island detachment can take longer during outages or under load.
Check the operator projection for Revoked and no pending intention, and the
public world for the living inhabitant. Review missing or mismatched bindings
manually. The worker skips them to protect unrelated inhabitants.

Retain the latest credential database across island restores. The gateway
rechecks terminal revocations even after successful delivery. Restoring an
older credential database can lose revocations or revive a rotated token.
Keep participant traffic closed until credential history has been reconciled.

## Back up after a planned shutdown

Stop the gateway to close participant intake and stop sending operator commands.
Gracefully stop the island and confirm it finished writing `latest.mks`. With
both services stopped, copy the snapshot, the matching scenario and canon, the
command log, any human records and their storage key, and the gateway database.
Use SQLite's backup API for the database so the copy includes committed changes
that may still be in the write-ahead log. Keep the backup private.

Restore to separate paths and check the island's account bindings before
starting the gateway. Check recent credential rotations and revocations before
reopening participant access. During rollback to an older island snapshot,
keep the newer gateway database, so current credential revocations can be
applied to restored bindings, and follow the steps below.

With `--resume` and `--log`, the island replays the commands logged after its
snapshot. That is what recovers participant actions after a crash.

## Return the island to an earlier save

Only the world goes back. Keep the current gateway database, so that revoked
and rotated credentials stay dead.

1. Stop the gateway, then the island.
2. Point the island at the earlier save:

   ```bash
   island rollback --scenario "$SCENARIO" --snapshot-dir "$SNAPSHOTS" \
     --to "$SNAPSHOTS/island-00001440.mks" --log "$LOG"
   ```

   The save and log it replaces are kept beside them as
   `*.before-rollback-N`. The log is cut back to the save. Do not move it away
   by hand instead: a save does not hold the commands before it, so the new log
   would begin part way through and replay to a different island.
3. Start the island with its usual `--resume` and `--log`.
4. Run `maer-gateway DB TREASURY STARTER rollback-status` with the gateway's
   usual island settings. It changes nothing. `missing` lists accounts the
   island no longer has, and `ledger_to_import` a cutover it has lost.
5. Admit each missing account again under the same account ID, or revoke it.
   An account with a balance in a lost cutover has to be admitted either way.
6. Run `rollback-repair`. It refuses while anyone is missing. Otherwise it
   links every account to its new body and sends the lost cutover again with
   the same amounts. Tokens do not change. It is safe to run again if it stops.
7. Start the gateway once `rollback-status` reports `"in_step":true`.

Until then the gateway refuses an account whose body does not match, and
answers `ledger_not_imported` to one whose old balance has not arrived. An
inhabitant ID can belong to somebody else after a rollback, so use the account
ID to tell people apart. To undo a rollback, stop both services and put the two
`*.before-rollback-N` files back. `rollback` cannot tell two runs of the same
scenario apart, so check the save came from this one.

## Verify an offline session

Preserve the matching scenario, canon and command log. On an operator machine
with private output permissions, run

```bash
umask 077
island replay --scenario "$SCENARIO" --log "$LOG" --provenance-json > audit.json
```

Use a fresh output path. Check the exit status before consuming the file.
The JSON array contains accepted commands in tick and sequence order through
the last logged command. Use `--until` for a shorter history. The same replay
budget applies as for a normal replay. Each record includes the result at
application time. A work start records the actor and scheduled duration.
Completion and subsequent biological events require separate world checks.
Refused submissions do not enter the accepted command log.

Keep this report private. It contains account IDs and social outcomes.
The exporter strips recognized credential labels and bearer tokens, and
redacts exact values supplied in ISLAND_CONTROL_TOKEN, ISLAND_READ_TOKEN,
MK_STORAGE_KEY, MAER_OPERATOR_TOKEN, MAER_TOKEN and COMPUTER_SERVICE_TOKEN.
Avoid putting secrets in user-provided identifiers. A log without its
matching scenario can provide command metadata but cannot reliably identify
the body that performed an external action.
