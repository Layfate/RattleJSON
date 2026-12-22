// Written by kernel/twin from kernel/src/lib.rt. Don't edit it: change that file, then run
// cargo run -p kernel-twin

//! The kernels: small, pure functions that the reader rests on, with
//! contracts that Rattle proves. `kernel/src/lib.rt` is the source;
//! `src/kernel.rs` is the same code for stock Rust, with the contracts taken
//! out (`kernel/twin` keeps them equal). The definitions that the
//! contracts name are in `kernel/specs/Lib.antt`.

// ---- Numbers ----

/// How far into a JSON number a text has got.
#[derive(Clone, Copy)]
pub enum Part {
    /// Nothing read yet.
    Start,
    /// After the minus sign.
    Minus,
    /// After a leading zero, which no digit may follow.
    Zero,
    /// In the digits of the whole part.
    Whole,
    /// After the decimal point.
    Point,
    /// In the digits of the fraction.
    Fraction,
    /// After the `e`.
    Exponent,
    /// After the exponent's sign.
    Sign,
    /// In the digits of the exponent.
    Power,
    /// Not a number, whatever follows.
    Wrong,
}

/// Whether a byte is an ASCII digit.
pub fn is_digit(byte: u8) -> bool {
    byte >= b'0' && byte <= b'9'
}

/// The first byte of the whole part.
fn whole_part(byte: u8) -> Part {
    if byte == b'0' {
        Part::Zero
    } else if is_digit(byte) {
        Part::Whole
    } else {
        Part::Wrong
    }
}

/// The byte after the last digit of a fraction, or of a whole part with none.
fn exponent_part(byte: u8) -> Part {
    if byte == b'e' || byte == b'E' { Part::Exponent } else { Part::Wrong }
}

/// The byte after the last digit of the whole part.
fn after_whole(byte: u8) -> Part {
    if byte == b'.' { Part::Point } else { exponent_part(byte) }
}

/// Where one more byte leads.
pub fn step(part: Part, byte: u8) -> Part {
    match part {
        Part::Start => {
            if byte == b'-' {
                Part::Minus
            } else {
                whole_part(byte)
            }
        }
        Part::Minus => whole_part(byte),
        Part::Zero => after_whole(byte),
        Part::Whole => {
            if is_digit(byte) {
                Part::Whole
            } else {
                after_whole(byte)
            }
        }
        Part::Point => {
            if is_digit(byte) {
                Part::Fraction
            } else {
                Part::Wrong
            }
        }
        Part::Fraction => {
            if is_digit(byte) {
                Part::Fraction
            } else {
                exponent_part(byte)
            }
        }
        Part::Exponent => {
            if byte == b'+' || byte == b'-' {
                Part::Sign
            } else if is_digit(byte) {
                Part::Power
            } else {
                Part::Wrong
            }
        }
        Part::Sign => {
            if is_digit(byte) {
                Part::Power
            } else {
                Part::Wrong
            }
        }
        Part::Power => {
            if is_digit(byte) {
                Part::Power
            } else {
                Part::Wrong
            }
        }
        Part::Wrong => Part::Wrong,
    }
}

/// Whether a number may end here.
pub fn accepts(part: Part) -> bool {
    match part {
        Part::Zero => true,
        Part::Whole => true,
        Part::Fraction => true,
        Part::Power => true,
        _ => false,
    }
}

/// Whether `text` is exactly one number of RFC 8259's grammar:
/// `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
pub fn is_number(text: &[u8]) -> bool {
    let mut part = Part::Start;
    for &byte in text {
        part = step(part, byte);
    }
    accepts(part)
}

// ---- UTF-8 ----

/// The byte at `index`, or `FF`, which no UTF-8 text holds, past the end.
pub fn byte_at(bytes: &[u8], index: usize) -> u8 {
    if index < bytes.len() { bytes[index] } else { 0xFF }
}

/// Whether a byte can only continue a UTF-8 sequence.
pub fn is_continuation(byte: u8) -> bool {
    byte >= 0x80 && byte <= 0xBF
}

/// How many bytes a UTF-8 sequence that starts with `lead` must have, or
/// `None` if no well-formed sequence starts with it (a continuation byte, an
/// overlong lead `C0` or `C1`, or `F5` and above).
pub fn sequence_length(lead: u8) -> Option<usize> {
    if lead < 0x80 {
        Some(1)
    } else if lead < 0xC2 {
        None
    } else if lead < 0xE0 {
        Some(2)
    } else if lead < 0xF0 {
        Some(3)
    } else if lead < 0xF5 {
        Some(4)
    } else {
        None
    }
}

/// Whether `second` may follow `lead` in a sequence of two or more bytes.
fn may_follow(lead: u8, second: u8) -> bool {
    if lead == 0xE0 {
        second >= 0xA0 && second <= 0xBF
    } else if lead == 0xED {
        second >= 0x80 && second <= 0x9F
    } else if lead == 0xF0 {
        second >= 0x90 && second <= 0xBF
    } else if lead == 0xF4 {
        second >= 0x80 && second <= 0x8F
    } else {
        second >= 0x80 && second <= 0xBF
    }
}

/// Checks the UTF-8 sequence at the start of `bytes` against the table of
/// well-formed sequences in the Unicode Standard (§3.9, table 3-7): no
/// overlong forms, no surrogates (U+D800 to U+DFFF) and nothing above
/// U+10FFFF. Returns its length, or the index of the first bad byte.
pub fn check_sequence(bytes: &[u8]) -> Result<usize, usize> {
    let lead = byte_at(bytes, 0);
    let length = match sequence_length(lead) {
        Some(length) => length,
        None => return Err(0),
    };
    if length == 1 {
        return Ok(1);
    }
    if !may_follow(lead, byte_at(bytes, 1)) {
        return Err(1);
    }
    if length == 2 {
        return Ok(2);
    }
    if !is_continuation(byte_at(bytes, 2)) {
        return Err(2);
    }
    if length == 3 {
        return Ok(3);
    }
    if !is_continuation(byte_at(bytes, 3)) {
        return Err(3);
    }
    Ok(4)
}

// ---- Escapes ----

/// The value of one hexadecimal digit.
pub fn hex_value(byte: u8) -> Option<u16> {
    if byte >= b'0' && byte <= b'9' {
        Some((byte - b'0') as u16)
    } else if byte >= b'a' && byte <= b'f' {
        Some((byte - b'a') as u16 + 10)
    } else if byte >= b'A' && byte <= b'F' {
        Some((byte - b'A') as u16 + 10)
    } else {
        None
    }
}

/// The code unit that the first four hexadecimal digits spell, as in
/// `\u00E9`.
pub fn hex4(digits: &[u8]) -> Option<u16> {
    let a = match hex_value(byte_at(digits, 0)) {
        Some(value) => value,
        None => return None,
    };
    let b = match hex_value(byte_at(digits, 1)) {
        Some(value) => value,
        None => return None,
    };
    let c = match hex_value(byte_at(digits, 2)) {
        Some(value) => value,
        None => return None,
    };
    let d = match hex_value(byte_at(digits, 3)) {
        Some(value) => value,
        None => return None,
    };
    Some(a * 0x1000 + b * 0x100 + c * 0x10 + d)
}

/// Whether a UTF-16 code unit is the first half of a surrogate pair.
pub fn is_high_surrogate(unit: u16) -> bool {
    unit >= 0xD800 && unit <= 0xDBFF
}

/// Whether a UTF-16 code unit is the second half of a surrogate pair.
pub fn is_low_surrogate(unit: u16) -> bool {
    unit >= 0xDC00 && unit <= 0xDFFF
}

/// The character that a surrogate pair stands for, or U+FFFD if the two
/// aren't a pair.
pub fn combine_surrogates(high: u16, low: u16) -> char {
    if !is_high_surrogate(high) || !is_low_surrogate(low) {
        return char::REPLACEMENT_CHARACTER;
    }
    let value = 0x10000 + (high as u32 - 0xD800) * 0x400 + (low as u32 - 0xDC00);
    match char::from_u32(value) {
        Some(c) => c,
        None => char::REPLACEMENT_CHARACTER,
    }
}
