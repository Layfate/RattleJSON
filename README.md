<h1 align="center">RattleJSON</h1>

<p align="center">
  A JSON library and command-line tool written in
  <a href="https://github.com/anthropics/rattle">Rattle</a>, with no dependencies.
</p>

<p align="center">
  <a href="https://github.com/Layfate/RattleJSON/actions/workflows/ci.yml"><img src="https://github.com/Layfate/RattleJSON/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/Layfate/RattleJSON/actions/workflows/fuzz.yml"><img src="https://github.com/Layfate/RattleJSON/actions/workflows/fuzz.yml/badge.svg" alt="Fuzz"></a>
  <a href="https://github.com/Layfate/RattleJSON/actions/workflows/supabase.yml"><img src="https://github.com/Layfate/RattleJSON/actions/workflows/supabase.yml/badge.svg" alt="Supabase"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0"></a>
</p>

Rattle is Anthropic's Rust-like language that proves programs correct down to
machine code. RattleJSON is a JSON library for it that takes correctness as
seriously as the language does:

- **Exactly RFC 8259.** It accepts every valid JSON text and refuses every
  invalid one in [JSONTestSuite](https://github.com/nst/JSONTestSuite) (318
  of 318), with its streaming parser giving the same answer, error position
  included, when the input arrives one byte at a time.
- **Errors you can act on.** Each has a stable code, a line and a column in
  characters, a hint, and a code frame.
- **Lossless numbers.** `12345678901234567890` and `0.1000000000000000055511151231257827`
  come back with every digit. Equality is by value (`1 == 1.0 == 10e-1`),
  computed exactly on the decimal digits.
- **Streaming.** A pull parser over any `std::io::Read`, in constant memory,
  that can also hand out whole values one at a time (for big arrays and JSON Lines).
- **Resource limits, on by default,** for depth, string, number and input
  size. No parser or writer recurses on the input's depth, so a million
  nested brackets are an error, not a crashed stack.
- **JSON Pointer** ([RFC 6901](https://www.rfc-editor.org/rfc/rfc6901)),
  **JSON Patch** ([RFC 6902](https://www.rfc-editor.org/rfc/rfc6902)) with
  all-or-nothing application and `diff`, and **canonical JSON**
  ([RFC 8785](https://www.rfc-editor.org/rfc/rfc8785)), each checked against
  its official test suite.
- **Repair, opt-in and on the record.** It fixes comments, trailing commas,
  single quotes, bare keys, `True`/`None`/`NaN`, truncated input, Markdown
  code fences and more, and returns a list of every change. Valid JSON comes
  back byte for byte.

## Status

**Experimental, for a research-preview language.** Don't rely on it in
production yet. Specifically:

- **Not yet compiled by Rattle.** The code keeps to Rattle's
  [Rust dialect](https://github.com/anthropics/rattle/blob/main/rattle/tests/dialect/README.md),
  and `BUILD.bazel` builds it with Rattle, but bootstrapping Rattle needs x86-64
  Linux, hours and 16–32 GB of memory, so hosted CI builds the same sources
  with stock Rust. See [docs/RATTLE.md](docs/RATTLE.md) to build it natively.
- **No proof has been run yet.** A Rattle build proves the crate free of
  undefined behaviour; the functional contracts (written in AnTT, Rattle's
  proof language) are planned. [VERIFICATION.md](VERIFICATION.md) lists what
  is proved, what is tested instead, and what is assumed.
- Everything is tested on every push: 69 unit tests, 8 doc tests, three official
  conformance suites, about 80,000 fixed-seed property cases and five
  libFuzzer targets.

## Using the library

Rattle has no package registry, so depend on it by path, by git, or as a Bazel
module ([docs/RATTLE.md](docs/RATTLE.md)):

```toml
[dependencies]
rattlejson = { git = "https://github.com/Layfate/RattleJSON" }
```

```rust
use rattlejson::{parse, to_string, to_string_pretty, Value};

let value = parse(r#"{"id": 12345678901234567890, "tags": ["a", "b"]}"#)?;
assert_eq!(value.pointer("/tags/1").and_then(Value::as_str), Some("b"));
assert_eq!(value.get("id").and_then(Value::as_u64), Some(12345678901234567890));
// Every digit survives.
assert_eq!(to_string(&value), r#"{"id":12345678901234567890,"tags":["a","b"]}"#);
```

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

## The `rattlejson` command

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

Prebuilt binaries are attached to each [release](https://github.com/Layfate/RattleJSON/releases):
a static x86-64 Linux build first, then Linux (glibc), macOS and Windows
builds. From source:

```sh
cargo install --git https://github.com/Layfate/RattleJSON rattlejson-cli
# or, with Rattle on x86-64 Linux:
bazel build //cli:rattlejson
```

## With supabase-rattle

[`examples/supabase`](examples/supabase/src/main.rs) uses
[supabase-rattle](https://github.com/Layfate/supabase-rattle) to read a
table, keeps a lossless snapshot of it, and prints a JSON Patch of what
changed since the last run. CI runs it against a real local Supabase with a
`bigint` id of `9007199254740993`, which a double would round to
`9007199254740992`:

```console
$ cargo run --manifest-path examples/supabase/Cargo.toml -- todos
todos: 1 change(s) since the last snapshot:
[
  {
    "op": "replace",
    "path": "/9007199254740993/done",
    "value": true
  }
]
```

## Performance

Median throughput on generated 8 MiB documents (`cargo run --release -p rattlejson-bench`),
on a 16-thread x86-64 Windows machine with stock Rust 1.100:

| Document | RattleJSON parse | RattleJSON validate | serde_json parse | RattleJSON write | serde_json write |
|---|---|---|---|---|---|
| API records | 60 MiB/s | 122 MiB/s | 60 MiB/s | 281 MiB/s | 255 MiB/s |
| Coordinates | 74 MiB/s | 178 MiB/s | 130 MiB/s | 359 MiB/s | 305 MiB/s |
| Long strings | 273 MiB/s | 342 MiB/s | 599 MiB/s | 694 MiB/s | 773 MiB/s |

Parsing keeps each number's digits rather than converting it to a double,
and checks every limit as it goes; serde_json's `Value` does neither. The
code is written to be proved first and to be fast second: no `unsafe`, no
SIMD, and plain loops that Rattle's prover can follow.

## Project layout

| Path | What |
|---|---|
| `src/` | The library: `reader.rs` (the streaming parser everything is built on), `tree.rs`, `write.rs`, `number.rs`, `unicode.rs`, `pointer.rs`, `patch.rs`, `canonical.rs`, `repair.rs`, `error.rs` |
| `cli/` | The `rattlejson` command |
| `tests/` | Conformance suites (`tests/data`, vendored with their licenses) and property tests |
| `fuzz/` | cargo-fuzz targets |
| `bench/` | The throughput benchmark |
| `examples/supabase/` | The supabase-rattle drift detector |

[ARCHITECTURE.md](ARCHITECTURE.md) explains the design,
[COMPATIBILITY.md](COMPATIBILITY.md) every choice that RFC 8259 leaves to the
implementation, and [ROADMAP.md](ROADMAP.md) what comes next.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), including the rules that keep the code
inside Rattle's dialect. Security reports go through
[SECURITY.md](SECURITY.md).

## License

Either of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), at your
option. The conformance suites under `tests/data` keep their own licenses
(MIT and Apache 2.0), which are next to them.
