# Performance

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

These are medians of five rounds on a shared GitHub-hosted runner (Xeon Platinum 8573C, rustc 1.100.1), so expect other figures elsewhere. RattleJSON keeps each number's digits and checks its limits as it parses, which serde_json's `Value` doesn't. Run [`bench/compare.py`](../bench/compare.py) to measure your own machine.
