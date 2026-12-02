# Build, operate, recover

[Docs](README.md) · [Full deployment guide](island/DEPLOYMENT.md)

| Task | Procedure |
| --- | --- |
| Package the backend | Run [`deploy/build-release.sh`](../deploy/build-release.sh); it stages the binary and reference packs in `dist/`. Test an installed copy outside the checkout as [CI](../.github/workflows/ci.yml) does. |
| Diagnose startup | Check startup logs and fixture paths. Verify that `/api/world` returns a clock. Set `ISLAND_REFERENCE_DIR` to the installed reference packs for an installed copy. |
| Preserve state before upgrades | Preserve the snapshot, command log, scenario and producing version. Validate restore on a disposable copy. Do not downgrade against the only copy of newer state. |
| Recover gateway state | Use the [SQLite recovery procedure](agent-world/RECOVERY.md), not the island snapshot procedure. |
| Review runtime configuration | Check [systemd](../deploy/island.service), [environment template](../deploy/island.env) and [Dockerfile](../deploy/Dockerfile). Keep development instances loopback-bound. |
