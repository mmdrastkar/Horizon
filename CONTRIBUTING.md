# Working on Project Horizon

Use stable Rust and the checked-in Cargo.lock. Read [the architecture](ARCHITECTURE.md), [security constraints](SECURITY.md) and [developer guide](docs/DEVELOPMENT.md). Keep native code isolated, document unsafe ownership and lifetime assumptions, and explain new dependencies in the inventory.

Run the following in the workspace root before handing off changes.

```text
cargo fmt --all --check
cargo check --workspace
cargo clippy --workspace --all-targets
cargo test --workspace
cargo build --workspace --release
```

For frame or networking changes run the [load lab](docs/PERFORMANCE.md). Use synthetic fixtures, loopback and explicit local approval on authorized devices. Record the actual platform, tests, observed failures and remaining checks in the [test report](docs/TESTING.md) and [roadmap](TASKS.md).

Keep permissions separate from authentication. Do not add unattended control, logging of secrets or automatic capture. Never commit service data, credentials, real screen recordings or private keys. Keep publication, licensing and external deployment decisions with the project owner.
