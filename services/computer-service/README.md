# Computer service

[Repository](../../README.md) · [Security](../../SECURITY.md)

Optional Node bridge for the island's computer integration. It is not needed to start the simulation and must remain private. [package.json](package.json) owns commands, [src](src/) owns implementation and [test](test/) holds the service tests.

```bash
cd services/computer-service
npm ci
npm test
```

These commands install and test, not deploy. Use Node 22 to match CI.
