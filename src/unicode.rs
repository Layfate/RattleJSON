//! UTF-8 validation, `\u` escapes and surrogate pairs. The parts that have
//! contracts are in `kernel/src/lib.rt` (see `VERIFICATION.md`).

use std::cmp::Ordering;

pub(crate) use crate::kernel::{
    check_sequence, combine_surrogates, hex_value, hex4, is_high_surrogate, is_low_surrogate, sequence_length,
};

/// Checks that all of `bytes` is UTF-8, returning the offset of the first
/// bad byte otherwise.
pub(crate) fn validate(bytes: &[u8]) -> Result<(), usize> {
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] < 0x80 {
            i += 1;
            continue;
        }
        match check_sequence(&bytes[i..]) {
            Ok(length) => i += length,
            Err(at) => return Err(i + at),
        }
    }
    Ok(())
}

/// Orders two strings by their UTF-16 code units, as RFC 8785 sorts keys.
/// That differs from byte order for characters above U+FFFF.
pub(crate) fn utf16_cmp(a: &str, b: &str) -> Ordering {
    let mut left = a.encode_utf16();
    let mut right = b.encode_utf16();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_the_standard_library() {
        // Every one- and two-byte input, and every three-byte input whose
        // first byte could start a sequence: they cover each row of the table.
        let mut a = 0u32;
        while a < 256 {
            let one = [a as u8];
            assert_eq!(validate(&one).is_ok(), std::str::from_utf8(&one).is_ok());
            let mut b = 0u32;
            while b < 256 {
                let two = [a as u8, b as u8];
                assert_eq!(validate(&two).is_ok(), std::str::from_utf8(&two).is_ok(), "{two:?}");
                if a >= 0xE0 {
                    for c in [0x00u8, 0x7F, 0x80, 0x8F, 0x90, 0x9F, 0xA0, 0xBF, 0xC0] {
                        let three = [a as u8, b as u8, c];
                        assert_eq!(validate(&three).is_ok(), std::str::from_utf8(&three).is_ok(), "{three:?}");
                        let four = [a as u8, b as u8, c, 0x80];
                        assert_eq!(validate(&four).is_ok(), std::str::from_utf8(&four).is_ok(), "{four:?}");
                    }
                }
                b += 1;
            }
            a += 1;
        }
    }

    #[test]
    fn reports_where_it_breaks() {
        assert_eq!(validate(b"ab\xC3\xA9cd"), Ok(()));
        assert_eq!(validate(b"ab\xC3"), Err(3));
        assert_eq!(validate(b"ab\xED\xA0\x80"), Err(3));
        assert_eq!(validate(b"\xF0\x9F\x98"), Err(3));
        assert_eq!(validate(b"\xFF"), Err(0));
    }

    #[test]
    fn escapes_and_pairs() {
        assert_eq!(hex4(b"00e9"), Some(0xE9));
        assert_eq!(hex4(b"D83D"), Some(0xD83D));
        assert_eq!(hex4(b"12G4"), None);
        assert_eq!(hex4(b"123"), None);
        assert_eq!(combine_surrogates(0xD83D, 0xDE00), '😀');
        assert!(is_high_surrogate(0xDBFF) && !is_high_surrogate(0xDC00));
        assert!(is_low_surrogate(0xDC00) && !is_low_surrogate(0xE000));
    }

    #[test]
    fn utf16_order_differs_from_bytes() {
        // U+FF61 sorts after U+1F600 by bytes, but before it by UTF-16 units
        // (0xFF61 against 0xD83D).
        assert_eq!(utf16_cmp("\u{FF61}", "\u{1F600}"), Ordering::Greater);
        assert_eq!("\u{FF61}".cmp("\u{1F600}"), Ordering::Less);
        assert_eq!(utf16_cmp("a", "ab"), Ordering::Less);
        assert_eq!(utf16_cmp("b", "ab"), Ordering::Greater);
        assert_eq!(utf16_cmp("x", "x"), Ordering::Equal);
    }
}
