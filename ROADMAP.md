# Roadmap

## Now: 0.1

The library, the CLI, the conformance suites, fuzzing, and a Bazel build
for Rattle that hasn't yet been run.

## Next: built and proved by Rattle

1. Build with Rattle on x86-64 Linux, fix what the dialect refuses, and get
   the automatic proof of freedom from undefined behaviour.
2. Contracts in AnTT for the kernels: UTF-8 sequences, the number grammar,
   exact number equality.
3. The reader: totality, abort-freedom, and the resource bounds.
4. The reader against an AnTT grammar of RFC 8259, and the writer against
   the reader.

[VERIFICATION.md](VERIFICATION.md) tracks each property.

## Later

- **Bindings for other languages.** Rattle can export a crate as a C library
  (`rattle_exports`), which would let Go, Python, Rust and TypeScript (through
  Node's N-API or WebAssembly) call the verified core. TypeScript bindings
  would be optional and generated, not a second implementation.
- **Faster parsing** where it doesn't cost provability: SIMD scanning of
  string runs once Rattle's `Simd` has contracts that make it worth proving.
- **JSON Schema** validation, built on the reader.
- **A streaming writer** to go with the streaming reader.
- **Faster `Object` lookups** for very large objects.

Ideas and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
