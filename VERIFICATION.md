# Verification: what is proved, what is tested, what is assumed

Rattle can prove a program free of undefined behaviour, and can check
functional contracts (`requires` / `ensures`, written in
[AnTT](https://github.com/anthropics/rattle/tree/main/antt)) down to the
machine code it emits. This file says how much of that RattleJSON has today,
how each property is checked until it is proved, and what every guarantee
rests on.

## Status

**No proof has been run yet.** The crate has not been compiled by the Rattle
toolchain, which needs x86-64 Linux, hours of bootstrap and 16–32 GB of
memory (see [docs/RATTLE.md](docs/RATTLE.md)). Everything below marked
*planned* waits on that. Nothing in this repository claims a proof that no
checker has accepted, and no AnTT file will be added until `bazel build`
checks it.

## How the code is prepared for proof

- **Safe code only.** `#![forbid(unsafe_code)]`, enforced in CI.
- **No dependencies.** Every line that runs is in `src/` (and Rattle's `std`).
- **No recursion on the input.** The reader, the tree builder and the writer
  keep explicit stacks, so termination and stack use depend on the input's
  length, not its nesting. The one exception is repair, whose recursion is
  capped at 1,024 levels.
- **Bounded resources.** Every allocation that the input controls is capped
  by [`Limits`](src/options.rs), and arithmetic on sizes and positions
  saturates.
- **Small, pure kernels,** kept apart so they can each get a contract:
  `unicode.rs` (UTF-8 sequences, `\u` escapes, surrogates), `number::is_valid`
  and `Decimal` (the number grammar and exact equality), `number::format_es`,
  `pointer::array_index`, `write::write_string`.
- **Plain control flow.** Explicit `match`es and counted loops rather than
  closures and iterator adapters, which Rattle's prover follows less easily.
  The clippy lints that would shorten them are allowed for that reason.

## Properties

| Property | Checked today | Planned |
|---|---|---|
| No undefined behaviour anywhere | Safe Rust only | Rattle's automatic proof on `bazel build //:rattlejson //cli:rattlejson` |
| `unicode::check_sequence` accepts exactly the well-formed UTF-8 sequences of Unicode §3.9, table 3-7 | Exhaustive test against `std::str::from_utf8` over every 1- and 2-byte input and every row of the table | `ensures` against a spec of table 3-7 as an AnTT predicate |
| `unicode::validate` returns the offset of the first ill-formed byte | Unit tests, property tests | `ensures` over the predicate above |
| `number::is_valid` accepts exactly RFC 8259's `number` production | 50,000 random strings over the number alphabet, compared with the parser; JSONTestSuite | `ensures result ≡ IsNumber text` with the grammar as an inductive type |
| `Number` equality is equality of the decimal values | Unit tests | `ensures` over a spec in ℤ × ℤ (significand, exponent) |
| The reader terminates on every input | By inspection: every event consumes at least one byte, and the states between two events form no cycle that consumes none; fuzzing | `#[total]`, with the unread input as the measure |
| The reader never aborts (no panic, no failed index) | libFuzzer on 5 targets, 20,000 mutated inputs per test run, JSONTestSuite | Abort-freedom contracts on `Reader::next_event` |
| The reader accepts exactly RFC 8259's grammar | JSONTestSuite: 95 of 95 `y_` accepted, 188 of 188 `n_` refused | Soundness and completeness against a grammar spec in AnTT (the hardest proof here; last) |
| Streaming and in-memory parsing agree, errors included | Every JSONTestSuite file and 20,000 mutated inputs, read one byte at a time | Follows from the reader's contract: one implementation serves both |
| Nesting never exceeds `max_depth`, strings `max_string_bytes`, numbers `max_number_chars`, input `max_input_bytes` | Unit tests at each limit | `ensures` on `Reader` |
| `parse(to_string(v)) == v` and the text is unchanged | 3,000 random values, both layouts; every JSONTestSuite `y_` file | Contract on `write` and the reader |
| Canonical output is canonical and idempotent | RFC 8785's test vectors; 2,000 random values | Contract on `canonical::to_canonical_string` |
| JSON Patch is all or nothing | The official suites check the document after each failure; property test | `ensures` that an `Err` leaves `doc` unchanged |
| `apply(diff(a, b), a) == b` | 3,000 random pairs | Contract on `patch::diff` |
| Repair's output is valid JSON | Checked at run time by the parser on every call, so it holds by construction once the parser is proved; fuzzing | Inherits from the reader |
| Repair leaves valid JSON unchanged and is idempotent | 2,000 random values; 20,000 mutated inputs; fuzzing | Contract on `repair` (planned last) |
| `format_es` spells a double as ECMAScript does | RFC 8785's vectors and unit tests | Not planned: it rests on Rust's float formatting (see below) |

## Order of work

1. **Build with Rattle.** Fix whatever the dialect refuses; get the automatic
   UB-freedom proof for the library and the CLI.
2. **The kernels.** Move `unicode.rs` and the number grammar into `.rt`
   modules (`#![dialect(Rust)]` keeps their semantics) with `#[total]` and
   functional `ensures`, specs in `specs/` and proofs in `proofs/`.
3. **The reader.** Totality, abort-freedom and the resource bounds.
4. **Grammar and round trip.** The reader against an AnTT grammar of RFC 8259,
   and the writer against the reader.

Each step lands only when `bazel build` accepts it, and its row above moves
from *planned* to *proved*.

## Trusted assumptions

Even with every planned proof done, these are assumed, not proved:

1. **The Rattle toolchain:** the compiler, AnTT's kernel, and Rattle's `std`.
   Rattle's surface language has no formal semantics yet, so its front end,
   including the Rust dialect's desugaring, is trusted.
2. **Rust's float routines,** for `Number::as_f64` (`str::parse::<f64>`) and
   for the shortest digits behind `format_es` (`{:e}`). Canonical JSON's
   numbers are only as right as they are.
3. **The operating system,** for the CLI's files and streams.
4. **The conformance suites' expected answers** under `tests/data`, which
   are vendored as published.
5. **Build cleanliness:** a Rattle verdict covers the build it came from;
   don't share Bazel or AnTT caches with people you don't trust.

## Known limits

- Dropping a `Value` nested deeper than the stack allows overflows it, as in
  most Rust JSON libraries. The default depth limit (512) keeps parsed values
  far from that; only values parsed with `Limits::none()` or built by hand
  can reach it.
- The cargo build is checked on Linux, macOS and Windows; the Rattle build
  targets x86-64 Linux only.
