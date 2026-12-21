# Changelog

All notable changes are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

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
