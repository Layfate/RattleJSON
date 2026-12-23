# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Verification

- CI builds the library and the command with Rattle, which proves them free of undefined behaviour, and publishes the proved command with its contracts, proofs and build log.
- Contracts, proved by Rattle, for the number grammar, UTF-8 sequences, hexadecimal escapes and surrogate pairs, in the new `kernel/`.
- Every number that the reader accepts has passed the proved check, also one split across two reads.
- Differential testing against serde_json, simd-json and sonic-rs, and a fuzz target for it.

### Bindings

- A C interface with one header, as a shared and a static library (`capi/`).
- Packages for Python (`bindings/python/`) and Node.js (`bindings/node/`).

### Project

- RattleJSON is now licensed under Apache 2.0 only. It was MIT or Apache 2.0.
- The benchmark measures peak memory too, and compares the builds of Rattle and rustc.
- Releases have the proved command, commands for ARM64 Linux, C libraries, Python wheels and a Node.js package. The Release workflow can be tried without publishing.
- The Bazel target of the command is now `//cli:rattlejson_cli`, because a Rattle program can't have two crates of one name.

## [0.1.0] - 2026-12-21

The first release.

### Library

- RFC 8259 parsing that accepts all 95 `y_` cases of JSONTestSuite and
  refuses all 188 `n_` cases, over bytes, strings or any `std::io::Read`.
- Errors with a stable code, line, column, hint and code frame.
- `Number`: lossless numbers with exact equality by value, `as_i64`,
  `as_u64`, `as_i128`, `as_u128`, `as_f64` and `from_f64`.
- `Reader`: a streaming pull parser with `next_event`, `next_value`,
  `skip_value`, and JSON Lines.
- `Limits` on depth, string, number and input size, with presets for
  untrusted input; no recursion on nesting when parsing or writing.
- Options for repeated keys (`Error`, `First`, `Last`, `Keep`) and lone
  surrogates (`Error`, `Replace`).
- Compact, pretty, ASCII-only and sorted output.
- JSON Pointer (RFC 6901), including the URI fragment form.
- JSON Patch (RFC 6902), all or nothing, and `diff`.
- Canonical JSON (RFC 8785).
- Opt-in repair of broken JSON with a record of every fix.

### Command line

- `rattlejson check`, `fmt`, `canon`, `fix`, `get`, `patch` and `diff`.

### Project

- A Bazel build for Rattle, and CI on Linux, macOS and Windows with stock
  Rust; conformance suites, property tests, fuzz targets, a benchmark, and an
  example with supabase-rattle that CI runs against a real Supabase.
