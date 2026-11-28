# Contributing

Thanks for helping improve `shortcut-engine`. This is a small, macOS-only Rust
crate: keep changes focused, document user-visible behavior, and verify on a Mac.

## Prerequisites

- **macOS 10.15+.** The crate links `ApplicationServices` directly, so a full
  build cannot be verified on Linux. (docs.rs compiles only for
  `x86_64-apple-darwin`.)
- **Rust 1.85+** (edition 2024 MSRV). `rust-toolchain.toml` requests stable with
  `rustfmt` and `clippy`.
- **Input Monitoring** permission for the *specific executable or host app* you
  run, granted in System Settings → Privacy & Security → Input Monitoring. The
  listen-only tap does not require Accessibility; that is only needed if you
  add event filtering or posting yourself. After granting permission, relaunch
  the process.

## Before opening a PR

Run all of the following on macOS:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

`cargo fmt --all` applies formatting if the check fails. Do not commit
`config.toml` — it is a local runtime file; `config.example.toml` is the single
starter config. Keep `Cargo.lock` tracked.

## Ignored FFI tests

Tests that install a real `CGEventTap` are marked `#[ignore]` because they need
permissions and a live keyboard session. Opt in explicitly:

```sh
SHORTCUT_ENGINE_FFI_TESTS=1 cargo test --test ffi_macos -- --ignored --nocapture --test-threads=1
```

Notes:

- Without the environment variable, ignored tests are skipped by the normal
  `cargo test` run.
- The two ignored FFI tests install a real tap: they require **Input Monitoring**
  (and possibly Accessibility on older macOS) for the *specific test binary*,
  usually under `target/debug/deps/`. Grant it there and restart the binary
  after granting.
- These tests observe global keyboard input: avoid typing passwords or other
  sensitive data while they run. They may require interactive key presses.

## Pull request flow

1. Fork/branch from `lexusletz/shortcut-engine` and make a scoped change.
2. Add or update tests for behavior changes; update the README and
   `config.example.toml` when syntax or runtime behavior changes.
3. Add an entry under `## [Unreleased]` in `CHANGELOG.md` for notable changes.
4. Run the checks above and include the commands and macOS version in the PR.
5. Open the PR and describe the motivation, behavior, and verification. CI is
   expected to check formatting, lints, and tests on macOS.

Report security issues privately as described in `SECURITY.md`, not in a public
issue.
