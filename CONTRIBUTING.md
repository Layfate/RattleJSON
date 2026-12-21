# Contributing

Thanks for helping. The most useful contributions right now:

1. **Building it with Rattle.** If you have a Rattle toolchain, run
   `bazel build //:rattlejson //cli:rattlejson` and `bazel test //:rattlejson_test`
   (see [docs/RATTLE.md](docs/RATTLE.md)), and open an issue or a pull request
   with whatever breaks.
2. **Proofs.** Contracts for the kernels listed in
   [VERIFICATION.md](VERIFICATION.md), starting with `unicode.rs`.
3. **Inputs that break it.** A crash, a wrong answer, or a repair that
   guesses badly. The smallest input that shows it is the best report.

## Checking a change

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release --test properties     # the property tests, faster
```

Fuzzing needs nightly Rust and cargo-fuzz, on Linux or macOS:
`cd fuzz && cargo +nightly fuzz run parse`. The targets are `parse`,
`repair`, `patch`, `canonical` and `number`.

The benchmark: `cargo run --release -p rattlejson-bench`.

Add a test for every change: a unit test beside the code for a module's own
behaviour, a case in `tests/properties.rs` for a property that should hold for
every input, and a line in `tests/conformance.rs` if it changes how a
JSONTestSuite case is decided (and then COMPATIBILITY.md too).

## Rules for the library

- **No dependencies, no `unsafe`.** CI checks both.
- **No recursion on the input's nesting** in parsing or writing. Use an
  explicit stack, as `reader.rs`, `tree.rs` and `write.rs` do.
- **Anything the input controls is bounded** by `Limits`, and arithmetic on
  sizes saturates or is checked.
- **Errors have a code and a position.** A new kind of error is a new
  `ErrorCode`, with a name, a summary and, if it helps, a hint.

## Writing code that Rattle accepts

The crate has to build both as stock Rust and as Rattle's
[Rust dialect](https://github.com/anthropics/rattle/blob/main/rattle/tests/dialect/README.md),
which is close to Rust 2024 but stricter in places that rustc won't catch:

- **`String` doesn't deref to `str`.** Write `text.as_str()` when passing a
  `String` where a `&str` is wanted, and don't index a `String` with `&s[..]`
  (index `s.as_str()` instead).
- **Spell out derefs of `&&str`** (`*value`) instead of relying on auto-deref.
- **Arithmetic panics on overflow, and a panic aborts the process.** Use
  `saturating_*` or `checked_*` wherever input could overflow.
- **Don't destructure arrays** with patterns like `let [a, b] = array;`.
- **No let chains and no `let ... else`.** Nest the `if let`s; clippy's
  `collapsible_if` is allowed for this reason.
- **No procedural macros, no build scripts, no crates** in `src/` or `cli/`.
  `macro_rules!` is fine.
- **`env!` reads only Bazel's `crate_env`.** Keep `BUILD.bazel`'s
  `CARGO_PKG_VERSION` equal to `Cargo.toml`'s version; the release workflow
  checks it.
- **Prefer plain `match`es and counted loops** to closures and iterator
  chains in the library, so the code stays easy to prove.

## Releasing

1. Move CHANGELOG.md's Unreleased section under the new version.
2. Set the version in `Cargo.toml`, `cli/Cargo.toml`, `MODULE.bazel` and
   `BUILD.bazel`'s `crate_env`.
3. Tag `vX.Y.Z` on `main` and push the tag. The release workflow checks the
   versions, builds the binaries and publishes the release.

## Commits

Keep commits focused, with a message that says what changed and why.
