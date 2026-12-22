<h1 align="center">RattleJSON</h1>

<p align="center">
  A strict, lossless JSON library and command-line tool, written in
  <a href="https://github.com/anthropics/rattle">Rattle</a>.
</p>

<p align="center">
  <a href="https://github.com/Layfate/RattleJSON/actions/workflows/ci.yml"><img src="https://github.com/Layfate/RattleJSON/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/Layfate/RattleJSON/actions/workflows/rattle.yml"><img src="https://github.com/Layfate/RattleJSON/actions/workflows/rattle.yml/badge.svg" alt="Rattle proof"></a>
  <a href="https://github.com/Layfate/RattleJSON/actions/workflows/fuzz.yml"><img src="https://github.com/Layfate/RattleJSON/actions/workflows/fuzz.yml/badge.svg" alt="Fuzz"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue" alt="License: MIT / Apache-2.0"></a>
</p>

<p align="center">
  <a href="#installation">Installation</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#library-guide">Library guide</a> ·
  <a href="#command-line">Command line</a> ·
  <a href="#verification">Verification</a> ·
  <a href="#performance">Performance</a> ·
  <a href="#documentation">Documentation</a>
</p>

RattleJSON parses, writes, queries, patches and repairs JSON. Rattle, Anthropic's Rust-like language for verified programs, proves its command-line tool free of undefined behaviour on every push. The same source also builds with stock Rust, and has bindings for C, Python and Node.js.

> [!WARNING]
> RattleJSON is experimental, and Rattle is a research preview. Neither is ready for production use.

## Features

- **Strict RFC 8259 parsing.** It gives the required answer on all 283 mandatory cases of [JSONTestSuite](https://github.com/nst/JSONTestSuite).
- **Precise errors.** Each has a stable code, a line and column, a code frame and, where one helps, a hint.
- **Lossless numbers.** Every digit is kept, and numbers compare by exact value.
- **Streaming.** A pull parser reads from any `std::io::Read` without holding the whole document.
- **Safe limits by default** on nesting, strings and numbers, with a stricter preset for untrusted input.
- **JSON standards.** JSON Pointer ([RFC 6901](https://www.rfc-editor.org/rfc/rfc6901)), JSON Patch with `diff` ([RFC 6902](https://www.rfc-editor.org/rfc/rfc6902)) and canonical JSON ([RFC 8785](https://www.rfc-editor.org/rfc/rfc8785)).
- **Repair on request.** It fixes comments, trailing commas, single quotes, truncated input and more, and reports every change.
- **No dependencies,** and no `unsafe` code in the library.

## Installation

**Library.** Add it to `Cargo.toml`:

```toml
[dependencies]
rattlejson = { git = "https://github.com/Layfate/RattleJSON" }
```

**Command-line tool:**

```sh
cargo install --git https://github.com/Layfate/RattleJSON rattlejson-cli
```

Both need Rust 1.88 or later. To build with Rattle, or to use the library from a Rattle project, see [docs/RATTLE.md](docs/RATTLE.md).

**Other languages:**

| Language | Implementation | Guide |
|---|---|---|
| C | Shared or static library with one header | [`capi/`](capi/README.md) |
| Python 3.9+ | The C library, through `ctypes` | [`bindings/python/`](bindings/python/README.md) |
| Node.js 20+ | WebAssembly | [`bindings/node/`](bindings/node/README.md) |

No version has been released yet, on GitHub or on a package registry, so everything is installed from source.

## Quick start

```rust
use rattlejson::{parse, to_string, Value};

let value = parse(r#"{"id": 12345678901234567890, "tags": ["a", "b"]}"#)?;
assert_eq!(value.pointer("/tags/1").and_then(Value::as_str), Some("b"));
assert_eq!(value.get("id").and_then(Value::as_u64), Some(12345678901234567890));
// Every digit survives.
assert_eq!(to_string(&value), r#"{"id":12345678901234567890,"tags":["a","b"]}"#);
```

The Python and Node.js packages also parse, write, format, repair, patch and diff:

```python
import rattlejson

rattlejson.loads('{"id": 12345678901234567890}')  # {'id': 12345678901234567890}
rattlejson.repair("{name: 'Ada',}").text          # '{"name": "Ada"}'
```

```js
import { parse, repair } from 'rattlejson';

parse('{"id": 12345678901234567890}'); // { id: 12345678901234567890n }
repair("{name: 'Ada',}").text; // '{"name": "Ada"}'
```

## Library guide

### Errors

```rust
let source = "{\n  \"tags\": [\"a\", \"b\",]\n}";
let error = rattlejson::parse(source).unwrap_err();
assert_eq!(error.code().name(), "trailing-comma");
assert_eq!((error.line(), error.column()), (2, 20));
print!("{}", error.frame(source.as_bytes()));
```

```text
  1 | {
> 2 |   "tags": ["a", "b",]
    |                    ^ trailing comma
```

`error.hint()` adds *"JSON doesn't allow a comma after the last element;
remove it"*. Every code is listed in [`ErrorCode`](src/error.rs).

### Options and limits

```rust
use rattlejson::{parse_with, DuplicateKeys, Limits, Options};

// Refuse repeated keys and lone surrogates; cap depth at 64, strings at 1 MiB
// and input at 16 MiB.
let value = parse_with(bytes, &Options::untrusted())?;

let custom = Options::default()
    .with_duplicate_keys(DuplicateKeys::First)
    .with_limits(Limits { max_depth: 32, ..Limits::default() });
```

| Option | Default | Choices |
|---|---|---|
| `duplicate_keys` | `Last` (as `JSON.parse`) | `Error`, `First`, `Last`, `Keep` |
| `lone_surrogates` (`"\uD800"`) | `Error` | `Error`, `Replace` (with U+FFFD) |
| `limits.max_depth` | 512 | any; `Limits::untrusted()` is 64 |
| `limits.max_string_bytes` | 256 MiB | 1 MiB untrusted |
| `limits.max_number_chars` | 4,096 | 100 untrusted |
| `limits.max_input_bytes` | unlimited | 16 MiB untrusted |
| `multiple_values` | `false` | `true` reads JSON Lines or concatenated JSON |

### Streaming

```rust
use rattlejson::{Event, Reader};

let file = std::fs::File::open("huge.json")?;
let mut reader = Reader::new(file);
assert_eq!(reader.next_event()?, Some(Event::BeginArray));
// One element in memory at a time.
while let Some(item) = reader.next_value()? {
    println!("{}", item.get("id").map(Value::to_string).unwrap_or_default());
}
```

`next_event` gives `BeginObject`, `Key`, `String`, `Number` and the rest,
`skip_value` skips a subtree without building it, and
`Options::with_multiple_values(true)` reads JSON Lines.

### Pointer, Patch and diff

```rust
use rattlejson::{parse, patch::{diff, Patch}, Pointer};

let mut doc = parse(r#"{"name": "Ada", "tags": ["a"]}"#)?;
let patch = Patch::parse(r#"[
    {"op": "test", "path": "/name", "value": "Ada"},
    {"op": "add", "path": "/tags/-", "value": "b"}
]"#)?;
patch.apply(&mut doc)?; // all or nothing

let before = parse(r#"{"a": 1, "b": [1]}"#)?;
let after = parse(r#"{"a": 2, "b": [1, 2]}"#)?;
assert_eq!(diff(&before, &after).to_value().to_string(),
    r#"[{"op":"replace","path":"/a","value":2},{"op":"add","path":"/b/1","value":2}]"#);
```

### Canonical JSON

```rust
let canonical = rattlejson::canonical::canonicalize(br#"{"b": 1.50, "a": "\u00e9"}"#)?;
assert_eq!(canonical, r#"{"a":"é","b":1.5}"#);
```

Keys sort by UTF-16 code units and numbers are spelled as JavaScript spells
them, as RFC 8785 requires, so the output can be hashed or signed. RFC 8785
treats numbers as doubles, so a canonical `12345678901234567890` is
`12345678901234567000`; `Number::is_exact_f64` says whether a number
survives. For a stable form that keeps every digit, write with
`WriteOptions { sort_keys: true, ..WriteOptions::compact() }`.

### Repair

```rust
use rattlejson::repair::repair;

let repaired = repair("```json\n{name: 'Ada', tags: ['a',], active: True,}\n```")?;
assert_eq!(repaired.text, "{\"name\": \"Ada\", \"tags\": [\"a\"], \"active\": true}\n");
for fix in &repaired.fixes {
    println!("{}:{} {}", fix.position.line, fix.position.column, fix.description());
}
```

Repair never runs unless you call it. [The module's docs](src/repair.rs) list
every kind of fix.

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

```console
$ rattlejson check config.json
config.json:3:20: error[trailing-comma]: trailing comma
    2 |   "name": "Ada",
  > 3 |   "tags": ["a", "b",],
      |                    ^ trailing comma
  hint: JSON doesn't allow a comma after the last element; remove it

$ rattlejson fix --write config.json
config.json:3:20: fixed[trailing-comma] removed a trailing comma: "," → ""
1 change written to config.json

$ rattlejson get /tags/0 --raw config.json
a
```

`check --format json` and `fix --format json` print machine-readable reports
for CI. `fmt --check` and `fix --check` exit 1 when a file would change. Run
`rattlejson --help` for every option.

## Verification

| What | How it is checked |
|---|---|
| The command that Rattle builds has no undefined behaviour | **Proved** |
| Numbers, UTF-8 and `\u` escapes are validated exactly as RFC 8259 and the Unicode Standard define them | **Proved** |
| The parser as a whole accepts exactly JSON | Tested: conformance suites, property tests, six fuzz targets, and 4 million texts per push compared with each of serde_json, simd-json and sonic-rs |

The proofs cover the build by Rattle. Builds by cargo, which include the C, Python and Node.js packages, compile the same source with rustc and are tested, not proved.

Each run of the [Rattle workflow](https://github.com/Layfate/RattleJSON/actions/workflows/rattle.yml) publishes the proved command with its contracts, proofs and checksums. [VERIFICATION.md](VERIFICATION.md) lists every property, and what the proofs assume.

## Performance

Throughput in MiB/s on generated documents of 8 MiB. Memory is the process's peak, as a multiple of the document's size, and includes the document itself.

| Document | Program | Parse | Validate | Write | Memory, parsing | Memory, validating |
|---|---|---:|---:|---:|---:|---:|
| API records | RattleJSON, built by Rattle | 95 | 148 | 486 | 9.8× | 1.1× |
| | RattleJSON, built by rustc | 54 | 148 | 348 | 12.2× | 1.3× |
| | serde_json, built by rustc | 75 | – | 374 | 16.3× | – |
| Coordinates | RattleJSON, built by Rattle | 123 | 171 | 742 | 8.8× | 1.1× |
| | RattleJSON, built by rustc | 74 | 168 | 712 | 9.8× | 1.3× |
| | serde_json, built by rustc | 130 | – | 426 | 7.8× | – |
| Long strings | RattleJSON, built by Rattle | 221 | 238 | 699 | 2.4× | 1.1× |
| | RattleJSON, built by rustc | 200 | 211 | 632 | 2.5× | 1.3× |
| | serde_json, built by rustc | 320 | – | 819 | 2.5× | – |

These are medians of five rounds on a shared GitHub-hosted runner (Xeon Platinum 8573C, rustc 1.100.1), so expect other figures elsewhere. RattleJSON keeps each number's digits and checks its limits as it parses, which serde_json's `Value` doesn't. Run [`bench/compare.py`](bench/compare.py) to measure your own machine.

## Documentation

| Document | Contents |
|---|---|
| [VERIFICATION.md](VERIFICATION.md) | What is proved, tested and assumed |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The design, and where the code is |
| [COMPATIBILITY.md](COMPATIBILITY.md) | Every choice that RFC 8259 leaves to the implementation |
| [docs/RATTLE.md](docs/RATTLE.md) | Building and proving with Rattle |
| [ROADMAP.md](ROADMAP.md) | What comes next |
| [CHANGELOG.md](CHANGELOG.md) | What changed |
| [`examples/supabase/`](examples/supabase/src/main.rs) | An example with [supabase-rattle](https://github.com/Layfate/supabase-rattle) that reports a table's changes as a JSON Patch |

## Contributing

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains the setup, the checks and the rules for code that Rattle accepts. Please report vulnerabilities privately, as [SECURITY.md](SECURITY.md) describes.

## License

RattleJSON is dual-licensed under the [MIT License](LICENSE-MIT) and the [Apache License 2.0](LICENSE-APACHE). You may use it under the terms of whichever license you choose.

The third-party test suites in `tests/data` are covered by their own licenses, which are included beside them.
