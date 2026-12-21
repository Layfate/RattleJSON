//! UTF-8 validation, `\u` escapes and surrogate pairs.
//!
//! These are small, pure functions with no allocation, kept apart so that
//! they can be given contracts and proved on their own (see
//! `VERIFICATION.md`).

use std::cmp::Ordering;

/// How many bytes a UTF-8 sequence that starts with `lead` must have, or
/// `None` if no valid sequence starts with it (a continuation byte, an
/// overlong lead `C0`/`C1`, or `F5` and above).
pub(crate) fn sequence_length(lead: u8) -> Option<usize> {
    match lead {
        0x00..=0x7F => Some(1),
        0xC2..=0xDF => Some(2),
        0xE0..=0xEF => Some(3),
        0xF0..=0xF4 => Some(4),
        _ => None,
    }
}

/// Checks one UTF-8 sequence at the start of `bytes`, following the table of
/// well-formed sequences in the Unicode Standard (§3.9, table 3-7): no
/// overlong forms, no surrogates (U+D800 to U+DFFF) and nothing above
/// U+10FFFF. Returns its length, or the index of the first bad byte.
pub(crate) fn check_sequence(bytes: &[u8]) -> Result<usize, usize> {
    if bytes.is_empty() {
        return Err(0);
    }
    let lead = bytes[0];
    let length = match sequence_length(lead) {
        Some(l) => l,
        None => return Err(0),
    };
    if length == 1 {
        return Ok(1);
    }
    // The second byte's range depends on the lead; the rest are 80..=BF.
    let (low, high) = match lead {
        0xE0 => (0xA0, 0xBF),
        0xED => (0x80, 0x9F),
        0xF0 => (0x90, 0xBF),
        0xF4 => (0x80, 0x8F),
        _ => (0x80, 0xBF),
    };
    if bytes.len() < 2 {
        return Err(1);
    }
    if bytes[1] < low || bytes[1] > high {
        return Err(1);
    }
    let mut i = 2;
    while i < length {
        if i >= bytes.len() {
            return Err(i);
        }
        if bytes[i] & 0xC0 != 0x80 {
            return Err(i);
        }
        i += 1;
    }
    Ok(length)
}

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

/// The value of one hexadecimal digit.
pub(crate) fn hex_value(b: u8) -> Option<u16> {
    match b {
        b'0'..=b'9' => Some(u16::from(b - b'0')),
        b'a'..=b'f' => Some(u16::from(b - b'a') + 10),
        b'A'..=b'F' => Some(u16::from(b - b'A') + 10),
        _ => None,
    }
}

/// The code unit that four hexadecimal digits spell, as in `\u00E9`.
pub(crate) fn hex4(digits: &[u8]) -> Option<u16> {
    if digits.len() < 4 {
        return None;
    }
    let mut value: u16 = 0;
    let mut i = 0;
    while i < 4 {
        let d = match hex_value(digits[i]) {
            Some(d) => d,
            None => return None,
        };
        value = (value << 4) | d;
        i += 1;
    }
    Some(value)
}

/// Whether a UTF-16 code unit is the first half of a surrogate pair.
pub(crate) fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

/// Whether a UTF-16 code unit is the second half of a surrogate pair.
pub(crate) fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

/// The character that a surrogate pair stands for.
pub(crate) fn combine_surrogates(high: u16, low: u16) -> char {
    let value = 0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
    match char::from_u32(value) {
        Some(c) => c,
        None => char::REPLACEMENT_CHARACTER,
    }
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
