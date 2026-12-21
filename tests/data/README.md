# Test data

Vendored, unchanged, from three conformance suites. Each keeps its own
license, which is next to it.

| Folder | Source | Commit | License |
|---|---|---|---|
| `JSONTestSuite/test_parsing` | [nst/JSONTestSuite](https://github.com/nst/JSONTestSuite) by Nicolas Seriot | `1ef36fa01286` | MIT ([LICENSE](JSONTestSuite/LICENSE)) |
| `json-patch-tests` | [json-patch/json-patch-tests](https://github.com/json-patch/json-patch-tests) | `2a928f9044aa` | Apache 2.0 ([LICENSE](json-patch-tests/LICENSE)) |
| `json-canonicalization` | [cyberphone/json-canonicalization](https://github.com/cyberphone/json-canonicalization) by Anders Rundgren (`testdata/input`, `testdata/output`) | `32a48195b9b2` | Apache 2.0 ([LICENSE](json-canonicalization/LICENSE)) |

`.gitattributes` marks this folder `-text`, so Git never changes a byte of it:
some cases test byte order marks, carriage returns and invalid UTF-8.
