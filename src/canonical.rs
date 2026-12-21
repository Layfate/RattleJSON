//! Canonical JSON, as RFC 8785 (the JSON Canonicalization Scheme) defines it.
//!
//! The same data always gives the same bytes, so the output can be hashed or
//! signed. RFC 8785 asks for:
//!
//! - no whitespace;
//! - object members sorted by key, comparing keys as UTF-16 code units;
//! - strings escaped only where JSON requires it, with the short escapes
//!   `\b \f \n \r \t` and lowercase `\u00xx` for other control characters;
//! - numbers as IEEE 754 doubles, spelled as JavaScript's `Number.prototype.toString`
//!   spells them.
//!
//! The last point means that numbers lose what a double can't hold: a
//! canonical `12345678901234567890` is `12345678901234567000`. Numbers too
//! large for a double, such as `1e400`, are refused, and so are objects with a
//! repeated key.
//!
//! ```
//! let text = r#"{"b": [1.50, 1e2, "é"], "a": {"z": null, "y": true}}"#;
//! let canonical = rattlejson::canonical::canonicalize(text.as_bytes()).unwrap();
//! assert_eq!(canonical, r#"{"a":{"y":true,"z":null},"b":[1.5,100,"é"]}"#);
//! ```

use crate::write::{Style, write};
use crate::{Options, Result, Value};

/// The canonical form of a value.
///
/// Fails with [`ErrorCode::NumberOutOfRange`](crate::ErrorCode::NumberOutOfRange)
/// for a number too large for a double, and with
/// [`ErrorCode::DuplicateKey`](crate::ErrorCode::DuplicateKey) for an object
/// with a repeated key.
pub fn to_canonical_string(value: &Value) -> Result<String> {
    let mut out = String::new();
    let style = Style { indent: None, ascii_only: false, sort_keys: true, canonical: true };
    write(&mut out, value, &style)?;
    Ok(out)
}

/// Parses JSON text, refusing repeated keys, and gives its canonical form.
pub fn canonicalize(text: &[u8]) -> Result<String> {
    let value = crate::parse_with(text, &Options::strict())?;
    to_canonical_string(&value)
}

/// Whether `text` is already in canonical form.
pub fn is_canonical(text: &[u8]) -> bool {
    match canonicalize(text) {
        Ok(canonical) => canonical.as_bytes() == text,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorCode;

    #[test]
    fn the_rfc_example() {
        // RFC 8785, section 3.2.2.
        let input = r#"{
          "numbers": [333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001],
          "string": "\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/",
          "literals": [null, true, false]
        }"#;
        let want = r#"{"literals":[null,true,false],"numbers":[333333333.3333333,1e+30,4.5,0.002,1e-27],"string":"€$\u000f\nA'B\"\\\\\"/"}"#;
        assert_eq!(canonicalize(input.as_bytes()).unwrap(), want);
        assert!(is_canonical(want.as_bytes()));
        assert!(!is_canonical(input.as_bytes()));
    }

    #[test]
    fn keys_sort_by_utf16_units() {
        // From RFC 8785, section 3.2.3.
        let input = "{\"\\u20ac\": \"Euro Sign\", \"\\r\": \"Carriage Return\", \"\\ufb33\": \"Hebrew Letter Dalet With Dagesh\", \"1\": \"One\", \"\\ud83d\\ude00\": \"Emoji: Grinning Face\", \"\\u0080\": \"Control\", \"\\u00f6\": \"Latin Small Letter O With Diaeresis\"}";
        let v = crate::parse(input).unwrap();
        let out = to_canonical_string(&v).unwrap();
        let keys: Vec<String> = crate::parse(out.as_str())
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.chars().map(|c| format!("{:04x}", c as u32)).collect::<Vec<_>>().join(" "))
            .collect();
        assert_eq!(keys, ["000d", "0031", "0080", "00f6", "20ac", "1f600", "fb33"]);
    }

    #[test]
    fn refusals() {
        assert_eq!(canonicalize(b"[1e400]").unwrap_err().code(), ErrorCode::NumberOutOfRange);
        assert_eq!(canonicalize(b"{\"a\":1,\"a\":2}").unwrap_err().code(), ErrorCode::DuplicateKey);
        let mut o = crate::Object::new();
        o.push("a", 1);
        o.push("a", 2);
        assert_eq!(to_canonical_string(&Value::Object(o)).unwrap_err().code(), ErrorCode::DuplicateKey);
    }

    #[test]
    fn numbers() {
        let out = canonicalize(b"[-0, 0.0, 1.0, 100, 1e21, 1e20, 12345678901234567890, 5e-324, 0.1]").unwrap();
        assert_eq!(out, "[0,0,1,100,1e+21,100000000000000000000,12345678901234567000,5e-324,0.1]");
    }
}
