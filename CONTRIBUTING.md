# Contributing

Bug reports, ideas and pull requests are welcome. For a larger change, open an issue first so that we can agree on the way.

## Build and check

You need Rust ([rustup](https://rustup.rs)) and, on the Mac, Apple's command line tools (`xcode-select --install`) with the macOS 26 SDK.

```sh
cargo test --workspace --locked
rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-gnu
# These still need a target C compiler for ring and bundled SQLite.
cargo check -p openfall --no-default-features --target x86_64-pc-windows-gnu --locked
cargo check -p openfall --no-default-features --target x86_64-unknown-linux-gnu --locked
sh scripts/mac-app.sh     # dist/Openfall.app with the bar, engine, overlay, review and runner
python3 scripts/bench-desktop.py   # observe/act timings against a practice app (needs Accessibility)
python3 scripts/bench-voice.py     # audio path timings from a fixed recording, offline
# Whole tasks with your real model in made-up apps: right or wrong, seconds, approvals. Costs tokens.
BENCH=openai TIMES=3 cargo test --release -p openfall practice_tasks -- --ignored --nocapture
```

For offline checks, use the same populated `CARGO_HOME` for tests and cross-checks. Run `cargo tree --offline --locked -p openfall --target x86_64-pc-windows-gnu` and repeat with `x86_64-unknown-linux-gnu` to check dependency resolution before compiling. If Cargo only lists prereleases for a locked stable dependency, check the cache and index used by that job.

`OPENFALL_E2E=1 cargo test -p openfall --test windows_e2e -- --ignored` (or `linux_e2e` under Xvfb) drives a real test app through `openfall mcp`; CI runs these in `.github/workflows/app.yml`.

`sh scripts/check-mac-bar.sh` checks the Mac bar, its listening and its welcome window, unseen and without a microphone. `sh scripts/check-mac-bar.sh look film tour` draws them into `build/look`, the animations moment by moment.

The workspace pins Rust 1.94. On Linux install `libxkbcommon-dev libwayland-dev libgl1-mesa-dev libx11-dev libasound2-dev pkg-config`.

## What a change needs

- **It works for every app.** No rules for one site or one program: Openfall has to manage apps it has never seen.
- **It never makes the safety rules looser.** The model may ask, but only the person can approve. Read [SECURITY.md](SECURITY.md) before you touch `risk.rs`, `stakes.rs` or `guard.rs`.
- **It comes with a test** that fails without it.
- **It holds no private data.** Use invented names, addresses and messages in tests, reports and screenshots.

Security problems go through a [private report](SECURITY.md#reporting-a-problem), not a public issue.
