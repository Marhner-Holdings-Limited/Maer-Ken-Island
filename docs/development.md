# Developer workflow

[Docs](README.md) · [Test tiers](TESTING.md) · [Source of truth](architecture/repository.md)

Use the [pinned Rust toolchain](../rust-toolchain.toml). CI uses Node 22 for the dashboard and computer service. The repository gate uses Python 3.9+ and the standard library.

Before behavior changes, capture a focused regression. Wire changes need coverage for old and new responses; persistence changes need restore and replay on disposable copies. Format owned files only if there are unrelated edits.

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --exclude island_ui --all-targets -- -D warnings
cargo test --locked --workspace --exclude island_ui
python3 scripts/check-repository.py
```

For desktop work, follow the [renderer checks](island/RENDER_STACK.md); a successful compile is not a rendered frame or responsive input. For simulation changes follow week/year acceptance in [CI](../.github/workflows/ci.yml). Record the exact checkout, commands, results and skipped coverage.
