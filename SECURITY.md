# Security and private reporting

Report suspected vulnerabilities privately to the repository owner through your existing authorized channel. Include affected revision, observed impact and enough detail to diagnose it. Do not file public reports with secrets, personal data, private endpoints or raw logs.

Keep local development on loopback and operator controls and computer-service private. Restrict deployment configuration, logs and backups. See [gateway credentials](docs/agent-world/CREDENTIALS.md) and [operations](docs/operations.md). Public exposure, credential rotation and destructive recovery require separate approval.

[CI](.github/workflows/ci.yml) checks Rust and npm advisories. Advisory checks do not prove authorization or deployment hardening; changes there require focused negative tests and recovery verification.
