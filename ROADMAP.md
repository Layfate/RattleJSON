# Roadmap

## Now

The library and the command, built and proved free of undefined behaviour by Rattle, with contracts for the number grammar, UTF-8 and escapes. Bindings for C, Python and Node.js, conformance suites, fuzzing and differential testing.

## Next: more proofs

1. The reader: totality, abort-freedom, and the resource bounds.
2. Exact number equality.
3. The reader against an AnTT grammar of RFC 8259, and the writer against the reader.

[VERIFICATION.md](VERIFICATION.md) tracks each property.

## Later

- **Packages on PyPI and npm.** For now they are files of each release.
- **A C library built by Rattle.** Rattle can export a crate to C (`rattle_exports`), so that the bindings could run its machine code instead of rustc's.
- **Faster parsing** where it doesn't cost provability: SIMD scanning of
  string runs once Rattle's `Simd` has contracts that make it worth proving.
- **JSON Schema** validation, built on the reader.
- **A streaming writer** to go with the streaming reader.
- **Faster `Object` lookups** for very large objects.

Ideas and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
