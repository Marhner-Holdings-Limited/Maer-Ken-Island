# World backup and recovery

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. These commands back up the prototype SQLite state, not the complete canonical living world. Hybrid recovery must restore a consistent snapshot and replay position covering native humans, external bindings, biology, lineage, ecology, economy and resources. Never roll back identity or grant assets by reconnecting. Separate backup files are not separate development checkouts. The behavior described below is local development work, not independently verified against this published revision.

Capture a point-in-time backup from the local operator CLI:

```sh
target/debug/maer-world "$DB" "$TREASURY" "$STARTER" backup "$BACKUP"
```

Use an operator-only destination directory and a **new** filename. The command
reads an existing world and checks its genesis parameters; it will not create
a replacement for a missing source or overwrite a destination. It uses
[SQLite VACUUM INTO](https://sqlite.org/lang_vacuum.html#vacuuminto) to include
committed WAL data without stopping the gateway. Do not substitute a file copy
of the live main database. The temporary output and final file are private
on Unix; retain matching access controls on backup copies.

Restore into a separate private directory while its gateway is stopped.
Keep the original world, and do not mix a restored database with any old
`-wal` or `-shm` sidecars. Verify it with the same genesis parameters:

```sh
target/debug/maer-world "$RESTORED_DB" "$TREASURY" "$STARTER" status
target/debug/maer-gateway "$RESTORED_DB" "$TREASURY" "$STARTER" serve 8096
```

The backup includes the journal, terrain and credential hashes as of the
snapshot. A token revoked **after** the snapshot may still be valid on the
restored world. Reapply later revocations before giving agents access. Do not
let both copies serve as the same authoritative world.

Run the recovery test after building the Rust binaries:
`PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-agent-backup.py`.

## Bounded SQLite snapshots & incremental replay

`mk_civilisation::Store` persists bounded world snapshots in the
`world_snapshots` table every 64 committed commands (and on explicit
`Store::checkpoint()` or `maer-world DB TREASURY STARTER checkpoint`), retaining
at most the two most recent snapshots.
On `Store::open` / `Store::refresh` / `Store::execute`, `replay` restores the
latest snapshot (failing closed on `StoreError::Corrupt` or terrain-binding
mismatch) and replays only commands with `seq > snapshot_seq`.
