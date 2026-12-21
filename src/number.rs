//! Lossless JSON numbers.

use std::fmt;

/// A JSON number, kept as the text it was written with, so that no digit is
/// lost: `12345678901234567890` and `0.1000000000000000055511151231257827`
/// both come back exactly as they went in.
///
/// Two numbers are equal when their values are, whatever their spelling:
/// `1`, `1.0`, `10e-1` and `0.1e1` are all equal. That comparison is exact,
/// on the decimal digits, with no rounding to floating point.
#[derive(Clone)]
pub struct Number {
    text: String,
}

impl Number {
    /// Reads a number written in JSON's grammar, such as `-12.5e3`. Returns
    /// `None` for anything else, including `+1`, `01`, `.5`, `NaN` and
    /// surrounding whitespace.
    pub fn parse(text: &str) -> Option<Number> {
        if is_valid(text.as_bytes()) { Some(Number { text: String::from(text) }) } else { None }
    }

    /// A number from text that is already known to be valid.
    pub(crate) fn from_valid(text: String) -> Number {
        Number { text }
    }

    /// The shortest number that reads back as `value`, spelled as JavaScript
    /// spells it (as RFC 8785 requires). `None` for NaN and the infinities,
    /// which JSON can't hold. Negative zero becomes `0`.
    pub fn from_f64(value: f64) -> Option<Number> {
        match format_es(value) {
            Some(text) => Some(Number { text }),
            None => None,
        }
    }

    /// The number as written.
    pub fn as_str(&self) -> &str {
        self.text.as_str()
    }

    /// Whether the value is a whole number, however it is written: `3`,
    /// `3.0` and `0.3e1` all are.
    pub fn is_integer(&self) -> bool {
        let d = Decimal::of(self.text.as_str());
        d.digits.is_empty() || d.exponent >= 0
    }

    /// Whether the value is below zero. `-0` isn't.
    pub fn is_negative(&self) -> bool {
        let d = Decimal::of(self.text.as_str());
        d.negative && !d.digits.is_empty()
    }

    /// The value as an `i64`, if it is a whole number in range.
    pub fn as_i64(&self) -> Option<i64> {
        match self.as_i128() {
            Some(v) => i64::try_from(v).ok(),
            None => None,
        }
    }

    /// The value as a `u64`, if it is a whole number in range.
    pub fn as_u64(&self) -> Option<u64> {
        match self.as_u128() {
            Some(v) => u64::try_from(v).ok(),
            None => None,
        }
    }

    /// The value as an `i128`, if it is a whole number in range.
    pub fn as_i128(&self) -> Option<i128> {
        let d = Decimal::of(self.text.as_str());
        let magnitude = match d.magnitude() {
            Some(m) => m,
            None => return None,
        };
        if d.negative {
            if magnitude == 1u128 << 127 {
                Some(i128::MIN)
            } else {
                match i128::try_from(magnitude) {
                    Ok(m) => Some(-m),
                    Err(_) => None,
                }
            }
        } else {
            i128::try_from(magnitude).ok()
        }
    }

    /// The value as a `u128`, if it is a whole number in range.
    pub fn as_u128(&self) -> Option<u128> {
        let d = Decimal::of(self.text.as_str());
        if d.negative && !d.digits.is_empty() {
            return None;
        }
        d.magnitude()
    }

    /// The nearest `f64`, rounded correctly. Numbers too large for a double
    /// give an infinity, and this can lose digits: keep the `Number` when
    /// you need them all.
    pub fn as_f64(&self) -> f64 {
        match self.text.as_str().parse::<f64>() {
            Ok(v) => v,
            // Unreachable for valid JSON numbers, which Rust's float syntax
            // includes.
            Err(_) => f64::NAN,
        }
    }

    /// Whether `as_f64` gives exactly this value, with nothing rounded.
    pub fn is_exact_f64(&self) -> bool {
        let value = self.as_f64();
        match Number::from_f64(value) {
            Some(back) => back == *self,
            None => false,
        }
    }
}

impl PartialEq for Number {
    fn eq(&self, other: &Number) -> bool {
        Decimal::of(self.text.as_str()).same_value(&Decimal::of(other.text.as_str()))
    }
}

impl Eq for Number {}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text.as_str())
    }
}

impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Number({})", self.text.as_str())
    }
}

macro_rules! number_from_integer {
    ($($t:ty),*) => {
        $(
            impl From<$t> for Number {
                fn from(value: $t) -> Number {
                    Number { text: value.to_string() }
                }
            }
        )*
    };
}

number_from_integer!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// Whether `text` is a number in JSON's grammar:
/// `-? (0 | [1-9][0-9]*) (. [0-9]+)? ([eE] [+-]? [0-9]+)?`.
pub(crate) fn is_valid(text: &[u8]) -> bool {
    let n = text.len();
    let mut i = 0;
    if i < n && text[i] == b'-' {
        i += 1;
    }
    if i >= n {
        return false;
    }
    if text[i] == b'0' {
        i += 1;
    } else if text[i].is_ascii_digit() {
        while i < n && text[i].is_ascii_digit() {
            i += 1;
        }
    } else {
        return false;
    }
    if i < n && text[i] == b'.' {
        i += 1;
        let start = i;
        while i < n && text[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    if i < n && (text[i] == b'e' || text[i] == b'E') {
        i += 1;
        if i < n && (text[i] == b'+' || text[i] == b'-') {
            i += 1;
        }
        let start = i;
        while i < n && text[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    i == n
}

/// The largest exponent kept exactly. Past it, exponents saturate, which only
/// matters for comparing numbers such as `1e10000000000000000` with
/// `1e10000000000000001`; the default limits keep numbers far shorter.
const EXPONENT_CAP: i64 = 1 << 60;

/// A number as sign, significant digits and a power of ten:
/// `(-1)^negative × digits × 10^exponent`, where `digits` has no leading or
/// trailing zeros (and is empty for zero).
struct Decimal {
    negative: bool,
    digits: Vec<u8>,
    exponent: i64,
}

impl Decimal {
    /// Splits a valid JSON number into its parts.
    fn of(text: &str) -> Decimal {
        let bytes = text.as_bytes();
        let n = bytes.len();
        let mut i = 0;
        let negative = n > 0 && bytes[0] == b'-';
        if negative {
            i = 1;
        }
        let mut all: Vec<u8> = Vec::new();
        while i < n && bytes[i].is_ascii_digit() {
            all.push(bytes[i]);
            i += 1;
        }
        let mut fraction: i64 = 0;
        if i < n && bytes[i] == b'.' {
            i += 1;
            while i < n && bytes[i].is_ascii_digit() {
                all.push(bytes[i]);
                fraction = fraction.saturating_add(1);
                i += 1;
            }
        }
        let mut exponent: i64 = 0;
        if i < n && (bytes[i] == b'e' || bytes[i] == b'E') {
            i += 1;
            let mut minus = false;
            if i < n && (bytes[i] == b'+' || bytes[i] == b'-') {
                minus = bytes[i] == b'-';
                i += 1;
            }
            while i < n && bytes[i].is_ascii_digit() {
                let digit = i64::from(bytes[i] - b'0');
                exponent = exponent.saturating_mul(10).saturating_add(digit);
                if exponent > EXPONENT_CAP {
                    exponent = EXPONENT_CAP;
                }
                i += 1;
            }
            if minus {
                exponent = -exponent;
            }
        }
        exponent = exponent.saturating_sub(fraction);
        let mut start = 0;
        while start < all.len() && all[start] == b'0' {
            start += 1;
        }
        let mut end = all.len();
        while end > start && all[end - 1] == b'0' {
            end -= 1;
            exponent = exponent.saturating_add(1);
        }
        let digits = all[start..end].to_vec();
        Decimal { negative, digits, exponent }
    }

    fn same_value(&self, other: &Decimal) -> bool {
        if self.digits.is_empty() || other.digits.is_empty() {
            return self.digits.is_empty() && other.digits.is_empty();
        }
        self.negative == other.negative && self.exponent == other.exponent && self.digits == other.digits
    }

    /// The absolute value as a `u128`, if it is a whole number that fits.
    fn magnitude(&self) -> Option<u128> {
        if self.digits.is_empty() {
            return Some(0);
        }
        if self.exponent < 0 {
            return None;
        }
        let zeros = match usize::try_from(self.exponent) {
            Ok(z) => z,
            Err(_) => return None,
        };
        if self.digits.len().saturating_add(zeros) > 39 {
            return None;
        }
        let mut value: u128 = 0;
        for &d in &self.digits {
            value = match value.checked_mul(10) {
                Some(v) => v,
                None => return None,
            };
            value = match value.checked_add(u128::from(d - b'0')) {
                Some(v) => v,
                None => return None,
            };
        }
        let mut k = 0;
        while k < zeros {
            value = match value.checked_mul(10) {
                Some(v) => v,
                None => return None,
            };
            k += 1;
        }
        Some(value)
    }
}

/// Spells a double as ECMAScript's `Number::toString` does: the shortest
/// digits that read back as the same double, in plain notation from 1e-6 up
/// to 1e21 and in exponent notation outside it. `None` if it isn't finite.
pub(crate) fn format_es(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(String::from("0"));
    }
    let mut out = String::new();
    let mut v = value;
    if v < 0.0 {
        out.push('-');
        v = -v;
    }
    // Rust prints the shortest digits that round-trip, as d.ddde±x.
    let scientific = format!("{v:e}");
    let (mantissa, exp_text) = match scientific.as_str().split_once('e') {
        Some(parts) => parts,
        None => return None,
    };
    let exp: i64 = match exp_text.parse() {
        Ok(e) => e,
        Err(_) => return None,
    };
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i64;
    let n = exp + 1;
    if k <= n && n <= 21 {
        out.push_str(digits.as_str());
        push_zeros(&mut out, n - k);
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        out.push_str(&digits.as_str()[..split]);
        out.push('.');
        out.push_str(&digits.as_str()[split..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        push_zeros(&mut out, -n);
        out.push_str(digits.as_str());
    } else {
        let e = n - 1;
        out.push_str(&digits.as_str()[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits.as_str()[1..]);
        }
        out.push('e');
        out.push(if e >= 0 { '+' } else { '-' });
        out.push_str(e.unsigned_abs().to_string().as_str());
    }
    Some(out)
}

fn push_zeros(out: &mut String, count: i64) {
    let mut i = 0;
    while i < count {
        out.push('0');
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(text: &str) -> Number {
        match Number::parse(text) {
            Some(v) => v,
            None => panic!("{text} should be a number"),
        }
    }

    #[test]
    fn grammar() {
        for good in [
            "0",
            "-0",
            "1",
            "-1",
            "10",
            "1.5",
            "0.5",
            "1e5",
            "1E+5",
            "1e-5",
            "-0.0e0",
            "123456789012345678901234567890",
        ] {
            assert!(is_valid(good.as_bytes()), "{good}");
        }
        for bad in [
            "", "-", "+1", "01", "-01", ".5", "1.", "1.e5", "1e", "1e+", "0x1", "NaN", "Infinity", " 1", "1 ", "1.5.5",
            "--1",
        ] {
            assert!(!is_valid(bad.as_bytes()), "{bad}");
        }
    }

    #[test]
    fn keeps_every_digit() {
        assert_eq!(n("12345678901234567890").as_str(), "12345678901234567890");
        assert_eq!(n("12345678901234567890").as_u64(), Some(12345678901234567890));
        assert_eq!(n("12345678901234567890").as_i64(), None);
        assert_eq!(n("-170141183460469231731687303715884105728").as_i128(), Some(i128::MIN));
        assert_eq!(n("340282366920938463463374607431768211455").as_u128(), Some(u128::MAX));
        assert_eq!(n("340282366920938463463374607431768211456").as_u128(), None);
    }

    #[test]
    fn equality_is_by_value() {
        assert_eq!(n("1"), n("1.0"));
        assert_eq!(n("1"), n("10e-1"));
        assert_eq!(n("100"), n("1e2"));
        assert_eq!(n("0"), n("-0.0e5"));
        assert_ne!(n("1"), n("-1"));
        assert_ne!(n("0.1"), n("0.10000000000000001"));
    }

    #[test]
    fn integers_however_written() {
        assert!(n("3.0").is_integer());
        assert!(n("0.3e1").is_integer());
        assert!(!n("3.5").is_integer());
        assert_eq!(n("2.5e1").as_i64(), Some(25));
        assert_eq!(n("1e400").as_i64(), None);
        assert_eq!(n("-0").as_u64(), Some(0));
        assert_eq!(n("-1").as_u64(), None);
    }

    #[test]
    fn floats() {
        assert_eq!(n("0.1").as_f64(), 0.1);
        assert_eq!(n("1e400").as_f64(), f64::INFINITY);
        assert!(n("0.5").is_exact_f64());
        assert!(!n("12345678901234567890").is_exact_f64());
    }

    #[test]
    fn javascript_spelling() {
        let cases: [(f64, &str); 16] = [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (100.0, "100"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (0.1, "0.1"),
            (9007199254740992.0, "9007199254740992"),
            (333333333.3333333, "333333333.3333333"),
        ];
        for (value, text) in cases {
            assert_eq!(format_es(value).as_deref(), Some(text), "{value}");
        }
        assert_eq!(format_es(f64::NAN), None);
        assert_eq!(format_es(f64::INFINITY), None);
    }
}
