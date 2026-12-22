# Architecture

## Project layout

| Path | What |
|---|---|
| `src/` | The library: `reader.rs` (the streaming parser everything is built on), `tree.rs`, `write.rs`, `number.rs`, `unicode.rs`, `pointer.rs`, `patch.rs`, `canonical.rs`, `repair.rs`, `error.rs` |
| `kernel/` | The functions with proved contracts, their specifications and proofs |
| `cli/` | The `rattlejson` command |
| `capi/`, `bindings/` | The C interface, and the Python and Node.js packages |
| `tests/` | Conformance suites (`tests/data`, vendored with their licenses) and property tests |
| `fuzz/` | cargo-fuzz targets |
| `differential/` | Comparison with serde_json, simd-json and sonic-rs |
| `bench/` | The benchmark of throughput and memory |
| `examples/supabase/` | The supabase-rattle drift detector |

## One parser

Everything that reads JSON goes through one state machine,
[`Reader`](src/reader.rs):

```text
            bytes (any std::io::Read, or a slice)
                          │
                    ┌─────▼─────┐
                    │  Reader   │  events: BeginObject, Key, String, Number, …
                    └─────┬─────┘
          ┌───────────────┼───────────────────────┐
    ┌─────▼─────┐   ┌─────▼──────┐          ┌─────▼─────┐
    │ validate  │   │ tree.rs    │          │ your code │
    │ (no tree) │   │ → Value    │          │ (stream)  │
    └───────────┘   └─────┬──────┘          └───────────┘
                          │
     ┌──────────┬─────────┼───────────┬──────────────┐
  write.rs  canonical.rs  pointer.rs  patch.rs     (repair.rs checks
  (text)    (RFC 8785)    (RFC 6901)  (RFC 6902)    its output here)
```

So `parse`, `validate`, `parse_reader`, `Reader::next_value`, the CLI's
streaming `check` and repair's final check all accept exactly the same
language, with the same errors at the same positions. The conformance and
property tests check that by feeding every input both whole and one byte at
a time.

## The reader

- **A state machine with an explicit stack** (`Start`, `Value`, `ArrayFirst`,
  `ObjectFirst`, `Key`, `After`, `End`), never recursion, so depth can't
  overflow the call stack.
- **One buffer.** It reads 64 KiB at a time and drops what it has used, so
  memory is that buffer, the open containers, and the token being read
  (capped by `Limits`). A token split across reads is copied out as it goes;
  nothing ever looks back.
- **Positions as it goes:** it counts lines and characters while consuming,
  so every error has an exact line and column at no extra pass, even for a
  stream.
- **Fast paths** copy runs of plain string characters, and whole numbers
  that lie inside the buffer, straight from it. Anything unusual (an escape,
  a token at the buffer's edge, an error) falls back to the byte-at-a-time
  path, which is the one that reports errors, so both give the same answer.
- **Errors stick:** after one, every call returns it again.

- **Proved decisions.** Whether a number, a UTF-8 sequence or a `\u` escape is
  valid is decided by the functions in [`kernel/`](kernel/src/lib.rt), which
  have contracts that Rattle proves ([VERIFICATION.md](VERIFICATION.md)).
  They are a crate of their own, because the Rust dialect of `src/` can't
  hold contracts. cargo compiles `src/kernel.rs`, a generated copy.

## Values

- [`Value`](src/value.rs) is the usual enum. [`Object`](src/object.rs) keeps
  members in order in a `Vec`; lookups scan it, which beats hashing for the
  small objects most JSON has. While parsing, objects past 16 members get a
  temporary index so repeated-key handling stays linear.
- [`Number`](src/number.rs) keeps its text. Conversions (`as_i64`, `as_u128`,
  `as_f64`, …) read it on demand, and equality compares exact decimal values,
  so no digit is lost until you ask for a lossy type.
- `==` on values is JSON's meaning: numbers by value, objects in any order.

## Writing

[`write.rs`](src/write.rs) is one iterative writer for compact, indented,
ASCII-only, sorted and canonical output. Numbers are written as they were
read, except in canonical form, which respells them as RFC 8785 requires.

## Repair

[`repair.rs`](src/repair.rs) is separate from the reader on purpose: the
strict parser stays small and exact, and the forgiving one can't make it
accept anything. Repair copies its input to the output, changing only what it
must and recording each change as a `Fix`. Then it runs its output through
the strict reader, so it can never return invalid JSON. It recurses (on
nesting, capped at 1,024 levels), because the forgiving grammar is easier to
follow that way.

## Why no dependencies

Rattle has no package registry, and every dependency would be more code to
trust or prove. The library uses only `std`; the CLI and the C interface
likewise. Only the benchmark, the differential tests (the parsers that they
compare with) and the fuzz targets (libfuzzer-sys) have dependencies, and none
of them is part of what ships.

## Bindings

[`capi/`](capi/src/lib.rs) wraps the library in C functions. It is a crate of its own, so that the library can go on forbidding `unsafe`. A call returns one result, which owns the document, the text or the error, and every pointer that C gets borrows from it.

Python and Node.js use the same functions, but crossing the boundary once for each value would be slow. So a document crosses it whole, as a [flat list of events](capi/src/events.rs) that each side turns into its own values. Python loads the shared library, and Node.js runs the crate as WebAssembly.
