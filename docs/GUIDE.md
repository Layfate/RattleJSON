# Library guide

How to use each part of the Rust library. [README.md](../README.md#installation) covers installation.

## Errors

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
remove it"*. Every code is listed in [`ErrorCode`](../src/error.rs).

## Options and limits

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

## Streaming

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

## Pointer, Patch and diff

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

## Canonical JSON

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

## Repair

```rust
use rattlejson::repair::repair;

let repaired = repair("```json\n{name: 'Ada', tags: ['a',], active: True,}\n```")?;
assert_eq!(repaired.text, "{\"name\": \"Ada\", \"tags\": [\"a\"], \"active\": true}\n");
for fix in &repaired.fixes {
    println!("{}:{} {}", fix.position.line, fix.position.column, fix.description());
}
```

Repair never runs unless you call it. [The module's docs](../src/repair.rs) list
every kind of fix.
