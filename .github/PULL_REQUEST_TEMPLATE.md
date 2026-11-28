## Summary

<!-- What changed and why? Link related issues. -->

## Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets -- -D warnings` passes
- [ ] `cargo test --all-targets` and `cargo test --doc` pass
- [ ] Docs/README updated if behavior or configuration changed
- [ ] Verified on macOS (with Input Monitoring granted for the exact binary where relevant; Accessibility only for legacy paths) and noted macOS/Rust versions

<!-- Reminder: gated macOS FFI tests that need a real event tap are not part of PR-gating CI. -->
