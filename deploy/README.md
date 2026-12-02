# Backend packaging

[Repository](../README.md) · [Operations](../docs/operations.md)

[build-release.sh](build-release.sh) stages local distribution artifacts (`--with-ui` for the desktop viewer, `--with-gateway` for `maer-gateway` / `maer-world` / `maer-terrain-overlay`). [Dockerfile](Dockerfile) and [island.service](island.service) describe runtime entry points. Use the [deployment guide](../docs/island/DEPLOYMENT.md) for configuration and state handling. A successful build is not approval to deploy.
