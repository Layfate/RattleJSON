# Verification: what is proved, what is tested, what is assumed

Rattle can prove a program free of undefined behaviour, and can check functional contracts (`requires` / `ensures`, written in [AnTT](https://github.com/anthropics/rattle/tree/main/antt)) down to the machine code it emits. This file says how much of that RattleJSON has, how the rest is checked, and what every guarantee rests on.

## Status

CI builds the kernels, the library and the command with the Rattle compiler on every push, and fails if any proof does. Each run of the [Rattle workflow](https://github.com/Layfate/RattleJSON/actions/workflows/rattle.yml) publishes the proved command with its contracts, proofs and build log, as [docs/RATTLE.md](docs/RATTLE.md#in-ci) describes.

**Proved:**

- **The `rattlejson` command that Rattle builds has no undefined behaviour,** whatever its input. That covers all the code in it: the library, the command and the parts of Rattle's `std` that they use.
- **The kernels meet their contracts,** and always end without a panic. They are the functions in [`kernel/src/lib.rt`](kernel/src/lib.rt):

| Function | What is proved |
|---|---|
| `is_number` | It accepts a text if and only if RFC 8259's `number` production does |
| `check_sequence` | The length that it gives is that of a well-formed UTF-8 sequence at the start of its input, and it refuses only input that starts with none, by table 3-7 of the Unicode Standard |
| `hex4`, `hex_value` | They read hexadecimal digits, in either case, as their value, and refuse anything else |
| `combine_surrogates` | It gives the character that a surrogate pair encodes, or U+FFFD for two units that aren't a pair |

To check what these mean, read the `ensures` clauses in that file and the definitions in [`kernel/specs/Lib.antt`](kernel/specs/Lib.antt), which follow the two standards line by line. AnTT checks the proofs, so you needn't read those.

The reader calls the kernels for each number, each character outside ASCII and each `\u` escape that it accepts.

**Not proved:**

- **That the parser accepts exactly JSON.** The contracts cover numbers and characters, but not how the reader uses them, nor the grammar of arrays, objects and strings. That is tested, as below.
- **That the library never panics.** A panic isn't undefined behaviour, and only the kernels are proved free of them.
- **Anything about a build by rustc:** the crate as cargo builds it, the other binaries of a release, and the C, Python and Node.js packages. They run the same source, whose safe Rust has no undefined behaviour if rustc is right. The C interface also has `unsafe` code of its own.

## How the code is prepared for proof

- **Safe code only.** `#![forbid(unsafe_code)]`, enforced in CI.
- **No dependencies.** Every line that runs is in `src/` or `kernel/` (and Rattle's `std`).
- **No recursion on the input.** The reader, the tree builder and the writer
  keep explicit stacks, so termination and stack use depend on the input's
  length, not its nesting. The one exception is repair, whose recursion is
  capped at 1,024 levels.
- **Bounded resources.** Every allocation that the input controls is capped
  by [`Limits`](src/options.rs), and arithmetic on sizes and positions
  saturates.
- **Small, pure kernels.** Those with contracts are a crate of their own, `kernel/`, in plain Rattle, since the Rust dialect has no contracts. Stock Rust compiles `src/kernel.rs`, the same code without the contracts, and a test keeps the two equal. `Decimal` (exact equality of numbers), `number::format_es`, `pointer::array_index` and `write::write_string` are the next candidates.
- **Plain control flow.** Explicit `match`es and counted loops rather than
  closures and iterator adapters, which Rattle's prover follows less easily.
  The clippy lints that would shorten them are allowed for that reason.

## Properties

| Property | Checked today | Planned |
|---|---|---|
| No undefined behaviour anywhere in the command | **Proved** | |
| `check_sequence` accepts exactly the well-formed UTF-8 sequences of Unicode §3.9, table 3-7 | **Proved**, and an exhaustive test against `std::str::from_utf8` over every 1- and 2-byte input and every row of the table | |
| `is_number` accepts exactly RFC 8259's `number` production | **Proved**, and 50,000 random strings over the number alphabet, compared with the parser | |
| `\u` escapes and surrogate pairs decode to the right character | **Proved** for each unit and pair; unit tests and differential tests for whole strings | |
| `unicode::validate` returns the offset of the first ill-formed byte | Unit tests, property tests | `ensures` over `check_sequence`'s contract |
| `Number` equality is equality of the decimal values | Unit tests | `ensures` over a spec in ℤ × ℤ (significand, exponent) |
| The reader terminates on every input | By inspection: every event consumes at least one byte, and the states between two events form no cycle that consumes none; fuzzing | `#[total]`, with the unread input as the measure |
| The reader never aborts (no panic, no failed index) | libFuzzer on 6 targets, 20,000 mutated inputs per test run, JSONTestSuite | Abort-freedom contracts on `Reader::next_event` |
| The reader accepts exactly RFC 8259's grammar, and reads the right values | JSONTestSuite: 95 of 95 `y_` accepted, 188 of 188 `n_` refused, by the builds of both compilers. [Differential tests](#differential-testing) against five other parsers | Soundness and completeness against a grammar spec in AnTT (the hardest proof here; last) |
| Streaming and in-memory parsing agree, errors included | Every JSONTestSuite file and 20,000 mutated inputs, read one byte at a time | Follows from the reader's contract: one implementation serves both |
| Nesting never exceeds `max_depth`, strings `max_string_bytes`, numbers `max_number_chars`, input `max_input_bytes` | Unit tests at each limit | `ensures` on `Reader` |
| `parse(to_string(v)) == v` and the text is unchanged | 3,000 random values, both layouts; every JSONTestSuite `y_` file | Contract on `write` and the reader |
| Canonical output is canonical and idempotent | RFC 8785's test vectors; 2,000 random values | Contract on `canonical::to_canonical_string` |
| JSON Patch is all or nothing | The official suites check the document after each failure; property test | `ensures` that an `Err` leaves `doc` unchanged |
| `apply(diff(a, b), a) == b` | 3,000 random pairs | Contract on `patch::diff` |
| Repair's output is valid JSON | Checked at run time by the parser on every call, so it holds by construction once the parser is proved; fuzzing | Inherits from the reader |
| Repair leaves valid JSON unchanged and is idempotent | 2,000 random values; 20,000 mutated inputs; fuzzing | Contract on `repair` (planned last) |
| `format_es` spells a double as ECMAScript does | RFC 8785's vectors and unit tests | Not planned: it rests on Rust's float formatting (see below) |

## Differential testing

[`differential/`](differential/src/lib.rs) gives the same texts to RattleJSON, serde_json, simd-json and sonic-rs. They have to accept the same ones and read the same values. The texts are JSONTestSuite's, random documents, and both with random damage. Every push compares 4 million texts with each parser, from a new seed, and fuzzes RattleJSON against serde_json for two minutes.

They differ only where a peer refuses a text that RattleJSON reads:

| What the text has | Who refuses it |
|---|---|
| A byte order mark at its start | All three |
| A number past a double's range, such as `1e400` | All three |
| 128 levels of nesting or more | serde_json, sonic-rs |
| A whole number past 64 bits | simd-json |

The test checks that a text has one of these before it lets a difference pass. The Python and Node.js packages are compared in the same way with Python's `json` and with `JSON.parse`.

## Order of work

1. ~~**Build with Rattle,** for the automatic proof that the library and the command have no undefined behaviour.~~ Done.
2. ~~**The kernels:** the number grammar, UTF-8 sequences and escapes.~~ Done.
3. **The reader.** Totality, abort-freedom and the resource bounds.
4. **Grammar and round trip.** The reader against an AnTT grammar of RFC 8259, and the writer against the reader.

Each step lands only when `bazel build` accepts it, and its row above moves from *planned* to *proved*.

## Trusted assumptions

Even with every planned proof done, these are assumed, not proved:

1. **The Rattle toolchain,** as [its threat model](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md)
   says: among others the front end, including the Rust dialect's, AnTT's
   kernel, the contracts of Rattle's `std`, and the model of the machine. It is
   a research preview, with known bugs.
2. **The compiler's executable.** CI uses one that others bootstrapped, and
   checks its hash ([docs/RATTLE.md](docs/RATTLE.md#in-ci)).
3. **The float routines of Rust's and Rattle's `std`,** for `Number::as_f64` (`str::parse::<f64>`) and
   for the shortest digits behind `format_es` (`{:e}`). Canonical JSON's
   numbers are only as right as they are.
4. **The operating system,** for the CLI's files and streams.
5. **The conformance suites' expected answers** under `tests/data`, which
   are vendored as published.
6. **Build cleanliness:** a Rattle verdict covers the build it came from;
   don't share Bazel or AnTT caches with people you don't trust.

## Known limits

- Dropping a `Value` nested deeper than the stack allows overflows it, as in
  most Rust JSON libraries. The default depth limit (512) keeps parsed values
  far from that; only values parsed with `Limits::none()` or built by hand
  can reach it.
- The cargo build is checked on Linux, macOS and Windows; the Rattle build
  targets x86-64 Linux only.
- Even the proved command can stop early if it runs out of stack or memory.
