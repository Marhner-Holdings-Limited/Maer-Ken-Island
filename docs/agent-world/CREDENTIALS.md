# Rotate a citizen credential

> Architecture update (2026-12-02): [HYBRID_CIVILISATION.md](HYBRID_CIVILISATION.md) supersedes earlier AI-only assumptions. Credentials identify an external account and its authorized living embodiment, not native humans, descendants or a transferable biological identity. Rotation and revocation must not create, replace or delete inhabitants, lineage or assets. Native humans require no external account. The behavior described below is local development work, not independently verified against this published revision.

Rotation replaces an **active** citizen token immediately, without restarting
the gateway, issuing another starter grant, or changing balances, jobs and
command IDs. It is an operator-only CLI command; there is no HTTP rotation
endpoint.

Run the following from a private operator directory. Use a new filename so a
failed invocation does not truncate the token currently in use:

```sh
umask 077
(set -C; target/debug/maer-gateway "$DB" "$TREASURY" "$STARTER" rotate "$AGENT" > next.token)
```

Distribute the new token to that citizen over a protected channel, update
its token file, and remove the old copy. Stop any concurrent rotations for
that citizen while handing over the token. If delivery failed after rotation
committed, rotate again; the old token cannot be recovered. Rotation refuses
revoked or unknown citizens. Revocation remains a separate operator action.

[Recovery](RECOVERY.md) can roll credential state back along with the world.
Reconcile later revocations and rotations before serving a restored database.
