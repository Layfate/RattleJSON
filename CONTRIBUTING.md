# Contributing

Thanks for helping. The most useful contributions right now:

1. **Proofs.** [VERIFICATION.md](VERIFICATION.md) lists what is proved and
   what isn't yet, and [docs/RATTLE.md](docs/RATTLE.md#changing-a-kernel)
   how to work on a contract. CI proves every pull request, so you don't need
   the toolchain to try one.
2. **Bindings** for other languages, over the C interface in `capi/`.
3. **Inputs that break it.** A crash, a wrong answer, or a repair that
   guesses badly. The smallest input that shows it is the best report.

## Checking a change

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --release --test properties     # the property tests, faster
cargo run --release -p rattlejson-differential   # against other parsers
```

For the bindings:

```sh
cargo build --release -p rattlejson-c
PYTHONPATH=bindings/python python bindings/python/tests/test_rattlejson.py
cd bindings/node && npm run build && npm test
```

Fuzzing needs nightly Rust and cargo-fuzz, on Linux or macOS:
`cd fuzz && cargo +nightly fuzz run parse`. The targets are `parse`,
`repair`, `patch`, `canonical`, `number` and `differential`.

For the benchmark, see the top of `bench/compare.py`.

Add a test for every change: a unit test beside the code for a module's own
behaviour, a case in `tests/properties.rs` for a property that should hold for
every input, and a line in `tests/conformance.rs` if it changes how a
JSONTestSuite case is decided (and then COMPATIBILITY.md too).

## Rules for the library

- **No dependencies, no `unsafe`.** CI checks both. The C interface needs
  `unsafe`, so it is a crate of its own, `capi/`.
- **`src/kernel.rs` is generated.** Change `kernel/src/lib.rt`, and run
  `cargo run -p kernel-twin`.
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
  `CARGO_PKG_VERSION` equal to `Cargo.toml`'s version; `tests/versions.rs`
  checks it.
- **Prefer plain `match`es and counted loops** to closures and iterator
  chains in the library, so the code stays easy to prove.

## Releasing

1. Move CHANGELOG.md's Unreleased section under the new version.
2. Set the version in `Cargo.toml` and in the files that `tests/versions.rs`
   lists, then run `cargo test --test versions`.
3. To try the release first, start the Release workflow by hand. It builds and
   checks every file, and publishes nothing.
4. Tag `vX.Y.Z` on `main` and push the tag. The workflow then does the same
   and publishes the release.

A release has these files, with their checksums in `SHA256SUMS`:

| File | What |
|---|---|
| `rattlejson-VERSION-x86_64-linux-proved.tar.gz` | The command that Rattle built and proved, with its contracts and proofs |
| `rattlejson-VERSION-TARGET.tar.gz` | The command built by rustc, for Linux (x86-64 and ARM64, static), macOS (ARM64) and Windows (x86-64) |
| `rattlejson-c-VERSION-TARGET.tar.gz` | The C header with the shared and static libraries, for the same platforms |
| `rattlejson-VERSION-py3-none-PLATFORM.whl` | The Python package, for the same platforms |
| `rattlejson-node-VERSION.tgz` | The Node.js package, for every platform |

## Commits

Keep commits focused, with a message that says what changed and why.
