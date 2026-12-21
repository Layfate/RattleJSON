# Compatibility

RFC 8259 leaves some choices to each implementation. These are RattleJSON's,
with the option that changes each one. The JSONTestSuite cases they decide are
pinned in `tests/conformance.rs`, so a change can't happen by accident.

| Question | RattleJSON | Option |
|---|---|---|
| Input encoding | UTF-8 only, as RFC 8259 §8.1 requires. UTF-16 and UTF-32 input is refused (`invalid-utf8`). | — |
| Byte order mark | Skipped at the very start (RFC 8259 §8.1 allows it). Anywhere else it is an error. | — |
| Invalid UTF-8 | Refused, with the offset of the first bad byte. | — |
| Lone surrogate escapes (`"\uD800"`) | Refused (`lone-surrogate`), since UTF-8 can't hold them. | `LoneSurrogates::Replace` puts U+FFFD in their place |
| Repeated keys | Accepted; the last value wins, in the place of the first key, as in JavaScript. | `DuplicateKeys::Error`, `First`, `Keep` |
| Numbers too big for a double (`1e400`, `123…` with 30 digits) | Accepted and kept exactly. `as_f64` gives an infinity; `as_i64` and friends give `None`. Canonical JSON refuses them. | `Limits::max_number_chars` (4,096) |
| `-0` | Kept as written; equal to `0`. | — |
| Nesting | Up to 512 levels; JSONTestSuite's 500 pass. | `Limits::max_depth` |
| Long strings | Up to 256 MiB each. | `Limits::max_string_bytes` |
| Input size | Unlimited. | `Limits::max_input_bytes` |
| Several values (`1 2`, JSON Lines) | An error (`trailing-content`) for `parse`. | `Options::multiple_values` with `Reader` or `validate` |
| Whitespace | Only space, tab, line feed and carriage return. A no-break space or a form feed outside a string is an error. | — (repair replaces them) |

## The 35 implementation-defined cases of JSONTestSuite

Accepted (12): the ten huge-number cases (`i_number_*`), kept losslessly;
`i_structure_500_nested_arrays`; and `i_structure_UTF-8_BOM_empty_object`.

Refused (23):

- **Invalid UTF-8** (10): `i_string_UTF-8_invalid_sequence`,
  `i_string_UTF8_surrogate_U+D800`, `i_string_invalid_utf-8`,
  `i_string_iso_latin_1`, `i_string_lone_utf8_continuation_byte`,
  `i_string_not_in_unicode_range`, `i_string_overlong_sequence_2_bytes`,
  `i_string_overlong_sequence_6_bytes`, `i_string_overlong_sequence_6_bytes_null`,
  `i_string_truncated-utf-8`.
- **Lone or misordered surrogate escapes** (10): `i_object_key_lone_2nd_surrogate`,
  `i_string_1st_surrogate_but_2nd_missing`, `i_string_1st_valid_surrogate_2nd_invalid`,
  `i_string_incomplete_surrogate_and_escape_valid`, `i_string_incomplete_surrogate_pair`,
  `i_string_incomplete_surrogates_escape_valid`, `i_string_invalid_lonely_surrogate`,
  `i_string_invalid_surrogate`, `i_string_inverted_surrogates_U+1D11E`,
  `i_string_lone_second_surrogate`. `LoneSurrogates::Replace` accepts all ten,
  with U+FFFD in place of each lone half (tested).
- **UTF-16 input** (3): `i_string_UTF-16LE_with_BOM`, `i_string_utf16BE_no_BOM`,
  `i_string_utf16LE_no_BOM`.

## Output

- Compact output has no whitespace; pretty output indents by two spaces (or
  what you choose) and puts `": "` after keys.
- Strings escape only `"`, `\` and U+0000 to U+001F (with the short forms
  `\b \f \n \r \t`), unless `ascii_only` is on. That is also exactly what
  RFC 8785 asks for.
- Numbers are written as they were read. `Number::from_f64` spells a double
  as JavaScript does.
