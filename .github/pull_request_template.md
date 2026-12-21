## What and why

## Checklist

- [ ] `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] A test covers the change (a unit test beside the code, or a case in `tests/`)
- [ ] The library still has no dependencies and no `unsafe`, and keeps to Rattle's dialect (see CONTRIBUTING.md)
- [ ] CHANGELOG.md has a line under Unreleased, if users would notice
