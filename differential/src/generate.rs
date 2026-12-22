//! Random documents, written with random spacing, escapes and spellings of
//! numbers, and random damage to them.

/// xorshift64*, so that a seed gives the same run everywhere.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16) % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

pub fn document(rng: &mut Rng) -> String {
    let mut out = String::new();
    let depth = rng.below(6);
    value(rng, depth, &mut out);
    out
}

fn space(rng: &mut Rng, out: &mut String) {
    if rng.below(4) == 0 {
        out.push_str(rng.pick(&[" ", "\n", "\t", "\r\n", "  "]));
    }
}

fn value(rng: &mut Rng, depth: usize, out: &mut String) {
    space(rng, out);
    match rng.below(if depth == 0 { 6 } else { 10 }) {
        0 => out.push_str(rng.pick(&["null", "true", "false"])),
        1..=3 => number(rng, out),
        4 | 5 => string(rng, out),
        6 | 7 => {
            out.push('[');
            space(rng, out);
            for i in 0..rng.below(5) {
                if i > 0 {
                    out.push(',');
                }
                value(rng, depth - 1, out);
            }
            out.push(']');
        }
        _ => {
            out.push('{');
            space(rng, out);
            for i in 0..rng.below(5) {
                if i > 0 {
                    out.push(',');
                    space(rng, out);
                }
                string(rng, out);
                space(rng, out);
                out.push(':');
                value(rng, depth - 1, out);
            }
            out.push('}');
        }
    }
    space(rng, out);
}

fn digits(rng: &mut Rng, most: usize, out: &mut String) {
    for _ in 0..=rng.below(most) {
        out.push_str(rng.pick(&["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]));
    }
}

fn number(rng: &mut Rng, out: &mut String) {
    // The edges of integers and doubles, where parsers go wrong.
    if rng.below(6) == 0 {
        out.push_str(rng.pick(&[
            "9223372036854775807",
            "9223372036854775808",
            "-9223372036854775808",
            "-9223372036854775809",
            "18446744073709551615",
            "18446744073709551616",
            "9007199254740993",
            "1.7976931348623157e308",
            "4.9406564584124654e-324",
            "2.2250738585072011e-308",
            "1e-400",
            "0.1000000000000000055511151231257827",
            "-0",
            "-0.0",
            "0e999",
            "123456789012345678901234567890",
        ]));
        return;
    }
    if rng.below(3) == 0 {
        out.push('-');
    }
    if rng.below(5) == 0 {
        out.push('0');
    } else {
        out.push_str(rng.pick(&["1", "2", "5", "9"]));
        if rng.below(2) == 0 {
            digits(rng, 22, out);
        }
    }
    if rng.below(3) == 0 {
        out.push('.');
        digits(rng, 20, out);
    }
    if rng.below(4) == 0 {
        out.push_str(rng.pick(&["e", "E", "e+", "e-", "E-"]));
        digits(rng, 2, out);
    }
}

fn string(rng: &mut Rng, out: &mut String) {
    out.push('"');
    for _ in 0..rng.below(8) {
        out.push_str(rng.pick(&[
            "a",
            "b",
            "key",
            " ",
            "/",
            "é",
            "ß",
            "€",
            "😀",
            "\u{2028}",
            "\u{7f}",
            "\u{ffff}",
            "\\\"",
            "\\\\",
            "\\/",
            "\\b",
            "\\f",
            "\\n",
            "\\r",
            "\\t",
            "\\u0000",
            "\\u00e9",
            "\\u00E9",
            "\\ud83d\\ude00",
            "\\uFFFF",
        ]));
    }
    out.push('"');
}

/// Changes a few bytes, so that most results are nearly JSON.
pub fn damage(rng: &mut Rng, source: &[u8]) -> Vec<u8> {
    const PIECES: [&[u8]; 28] = [
        b"\"",
        b"\\",
        b"{",
        b"}",
        b"[",
        b"]",
        b",",
        b":",
        b"0",
        b"-",
        b"+",
        b".",
        b"e",
        b"\\u",
        b"\\ud800",
        b"\\udc00",
        b"\x00",
        b"\x1f",
        b"\x7f",
        b"\x80",
        b"\xc0\xaf",
        b"\xed\xa0\x80",
        b"\xf4\x90\x80\x80",
        b"\xef\xbb\xbf",
        b"NaN",
        b"//",
        b"'",
        b" ",
    ];
    let mut data = source.to_vec();
    for _ in 0..=rng.below(3) {
        let at = rng.below(data.len() + 1);
        match rng.below(5) {
            0 if at < data.len() => {
                data.remove(at);
            }
            1 if at < data.len() => data[at] = rng.below(256) as u8,
            2 => data.truncate(at),
            3 => {
                let end = (at + rng.below(8)).min(data.len());
                let copy = data[at..end].to_vec();
                data.splice(at..at, copy);
            }
            _ => {
                data.splice(at..at, PIECES[rng.below(PIECES.len())].iter().copied());
            }
        }
    }
    data
}
