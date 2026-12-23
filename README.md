# RattleJSON

[![CI](https://github.com/Layfate/RattleJSON/actions/workflows/ci.yml/badge.svg)](https://github.com/Layfate/RattleJSON/actions/workflows/ci.yml)
[![Rattle proof](https://github.com/Layfate/RattleJSON/actions/workflows/rattle.yml/badge.svg)](https://github.com/Layfate/RattleJSON/actions/workflows/rattle.yml)

A strict, lossless JSON library and command-line tool, written in [Rattle](https://github.com/anthropics/rattle), Anthropic's Rust-like language for verified programs. It also builds with stock Rust, and has bindings for C, Python and Node.js.

> [!WARNING]
> RattleJSON is experimental, and Rattle is a research preview. Neither is ready for production use.

## Features

- Strict RFC 8259 parsing, with errors that give the line, the column and a hint
- Lossless numbers: every digit is kept
- Streaming from any `std::io::Read`
- Limits on nesting, strings and numbers, with a stricter preset for untrusted input
- JSON Pointer, JSON Patch, `diff` and canonical JSON
- Optional repair of broken JSON, with a record of every change
- No dependencies, and no `unsafe` code in the library

## Installation

RattleJSON has no release yet, so it installs from source. It needs Rust 1.88 or later.

Library, in `Cargo.toml`:

```toml
[dependencies]
rattlejson = { git = "https://github.com/Layfate/RattleJSON" }
```

Command-line tool:

```sh
cargo install --git https://github.com/Layfate/RattleJSON rattlejson-cli
```

For other languages, see the guides for [C](capi/README.md), [Python](bindings/python/README.md) and [Node.js](bindings/node/README.md).

## Usage

```rust
use rattlejson::{parse, to_string, Value};

let value = parse(r#"{"id": 12345678901234567890, "tags": ["a", "b"]}"#)?;
assert_eq!(value.pointer("/tags/1").and_then(Value::as_str), Some("b"));
// Every digit survives.
assert_eq!(to_string(&value), r#"{"id":12345678901234567890,"tags":["a","b"]}"#);
```

The [library guide](docs/GUIDE.md) covers errors, options, streaming, patches, canonical JSON and repair.

## Command line

```text
rattlejson check  [FILE...]          Check that each file is valid JSON
rattlejson fmt    [FILE]             Pretty-print (or --compact)
rattlejson canon  [FILE]             Write RFC 8785 canonical JSON
rattlejson fix    [FILE]             Repair broken JSON, listing each change
rattlejson get    POINTER [FILE]     Print the value at an RFC 6901 pointer
rattlejson patch  PATCH [FILE]       Apply an RFC 6902 patch file
rattlejson diff   FROM TO            Print the RFC 6902 patch from FROM to TO
```

Run `rattlejson --help` for every option.

## Verification

On every push, Rattle proves that the command it builds has no undefined behaviour, and that numbers, UTF-8 and `\u` escapes are validated exactly as their standards define. The parser as a whole is tested, not proved, and so are builds by cargo, which include the C, Python and Node.js packages. [VERIFICATION.md](VERIFICATION.md) has the details.

## Documentation

- [Library guide](docs/GUIDE.md)
- [Performance](docs/PERFORMANCE.md)
- [Architecture](ARCHITECTURE.md)
- [Compatibility](COMPATIBILITY.md)
- [Building with Rattle](docs/RATTLE.md)
- [Roadmap](ROADMAP.md)
- [Changelog](CHANGELOG.md)

See [CONTRIBUTING.md](CONTRIBUTING.md) to contribute, and [SECURITY.md](SECURITY.md) to report a vulnerability.

## License

[Apache 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
