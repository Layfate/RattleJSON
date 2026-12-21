//! JSON Pointer, as RFC 6901 defines it: a path such as `/users/0/name`
//! that names one value in a document.
//!
//! ```
//! use rattlejson::{Pointer, parse};
//!
//! let doc = parse(r#"{"a/b": {"m~n": [10, 20]}}"#).unwrap();
//! let p = Pointer::parse("/a~1b/m~0n/1").unwrap();
//! assert_eq!(p.tokens(), ["a/b", "m~n", "1"]);
//! assert_eq!(p.get(&doc).and_then(|v| v.as_i64()), Some(20));
//! assert_eq!(p.to_string(), "/a~1b/m~0n/1");
//! ```

use std::fmt;

use crate::error::{Error, ErrorCode};
use crate::{Result, Value};

/// A parsed JSON Pointer: the reference tokens, with `~0` and `~1` decoded.
/// The empty pointer names the whole document.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Pointer {
    tokens: Vec<String>,
}

impl Pointer {
    /// The pointer to the whole document, written as the empty string.
    pub fn root() -> Pointer {
        Pointer { tokens: Vec::new() }
    }

    /// A pointer made of the given tokens, which need no escaping.
    pub fn from_tokens<I: IntoIterator<Item = S>, S: Into<String>>(tokens: I) -> Pointer {
        Pointer { tokens: tokens.into_iter().map(Into::into).collect() }
    }

    /// Reads a pointer in RFC 6901's string form: empty, or `/` followed by
    /// tokens separated by `/`, in which `~1` stands for `/` and `~0` for `~`.
    /// Any other `~` is an error.
    pub fn parse(text: &str) -> Result<Pointer> {
        if text.is_empty() {
            return Ok(Pointer::root());
        }
        if !text.starts_with('/') {
            return Err(
                Error::new(ErrorCode::InvalidPointer).with_detail(format!("{text:?} must be empty or start with '/'"))
            );
        }
        let mut tokens = Vec::new();
        for raw in text[1..].split('/') {
            tokens.push(unescape(raw, text)?);
        }
        Ok(Pointer { tokens })
    }

    /// Reads a pointer in URI fragment form (RFC 6901, section 6), such as
    /// `#/a%20b/0`: a `#`, then the string form with `%XX` escapes.
    pub fn parse_fragment(text: &str) -> Result<Pointer> {
        let rest = match text.strip_prefix('#') {
            Some(r) => r,
            None => {
                return Err(Error::new(ErrorCode::InvalidPointer).with_detail(format!("{text:?} must start with '#'")));
            }
        };
        let decoded = percent_decode(rest, text)?;
        Pointer::parse(decoded.as_str())
    }

    /// The decoded tokens.
    pub fn tokens(&self) -> &[String] {
        self.tokens.as_slice()
    }

    /// Whether this is the pointer to the whole document.
    pub fn is_root(&self) -> bool {
        self.tokens.is_empty()
    }

    /// Adds a token at the end.
    pub fn push<S: Into<String>>(&mut self, token: S) {
        self.tokens.push(token.into());
    }

    /// The pointer with one more token.
    pub fn join<S: Into<String>>(&self, token: S) -> Pointer {
        let mut p = self.clone();
        p.push(token);
        p
    }

    /// The pointer to the parent, and the last token. `None` for the root.
    pub fn split_last(&self) -> Option<(Pointer, &str)> {
        match self.tokens.split_last() {
            Some((last, rest)) => Some((Pointer { tokens: rest.to_vec() }, last.as_str())),
            None => None,
        }
    }

    /// Whether `self` names a value inside the one that `other` names
    /// (and not that value itself).
    pub fn is_inside(&self, other: &Pointer) -> bool {
        self.tokens.len() > other.tokens.len() && self.tokens[..other.tokens.len()] == other.tokens[..]
    }

    /// The value it names in `doc`.
    pub fn get<'a>(&self, doc: &'a Value) -> Option<&'a Value> {
        let mut current = doc;
        for token in &self.tokens {
            current = match current {
                Value::Object(o) => o.get(token.as_str())?,
                Value::Array(items) => items.get(array_index(token.as_str())?)?,
                _ => return None,
            };
        }
        Some(current)
    }

    /// The value it names in `doc`, to change.
    pub fn get_mut<'a>(&self, doc: &'a mut Value) -> Option<&'a mut Value> {
        let mut current = doc;
        for token in &self.tokens {
            current = match current {
                Value::Object(o) => o.get_mut(token.as_str())?,
                Value::Array(items) => items.get_mut(array_index(token.as_str())?)?,
                _ => return None,
            };
        }
        Some(current)
    }

    /// The URI fragment form, such as `#/a%20b/0`.
    pub fn to_fragment(&self) -> String {
        let mut out = String::from("#");
        for b in self.to_string().bytes() {
            if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/".contains(&b) {
                out.push(char::from(b));
            } else {
                out.push_str(format!("%{b:02X}").as_str());
            }
        }
        out
    }
}

impl fmt::Display for Pointer {
    /// The string form, with `~` written as `~0` and `/` as `~1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for token in &self.tokens {
            f.write_str("/")?;
            for c in token.chars() {
                match c {
                    '~' => f.write_str("~0")?,
                    '/' => f.write_str("~1")?,
                    _ => write!(f, "{c}")?,
                }
            }
        }
        Ok(())
    }
}

impl std::str::FromStr for Pointer {
    type Err = Error;
    fn from_str(text: &str) -> Result<Pointer> {
        Pointer::parse(text)
    }
}

/// Reads an array index token: `0`, or digits with no leading zero. `-`
/// (past the end) and anything else give `None`.
pub(crate) fn array_index(token: &str) -> Option<usize> {
    let bytes = token.as_bytes();
    if bytes.is_empty() || (bytes.len() > 1 && bytes[0] == b'0') {
        return None;
    }
    let mut value: usize = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?.checked_add(usize::from(b - b'0'))?;
    }
    Some(value)
}

fn unescape(raw: &str, whole: &str) -> Result<String> {
    if !raw.contains('~') {
        return Ok(String::from(raw));
    }
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '~' {
            match chars.next() {
                Some('0') => out.push('~'),
                Some('1') => out.push('/'),
                _ => {
                    return Err(Error::new(ErrorCode::InvalidPointer)
                        .with_detail(format!("in {whole:?}, '~' must be followed by 0 or 1")));
                }
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn percent_decode(text: &str, whole: &str) -> Result<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let high = if i + 1 < bytes.len() { crate::unicode::hex_value(bytes[i + 1]) } else { None };
            let low = if i + 2 < bytes.len() { crate::unicode::hex_value(bytes[i + 2]) } else { None };
            match (high, low) {
                (Some(h), Some(l)) => {
                    out.push(((h << 4) | l) as u8);
                    i += 3;
                }
                _ => {
                    return Err(Error::new(ErrorCode::InvalidPointer).with_detail(format!("bad %-escape in {whole:?}")));
                }
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    match String::from_utf8(out) {
        Ok(s) => Ok(s),
        Err(_) => Err(Error::new(ErrorCode::InvalidPointer).with_detail(format!("{whole:?} decodes to invalid UTF-8"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    /// RFC 6901, section 5.
    fn example() -> Value {
        parse(
            r#"{
              "foo": ["bar", "baz"],
              "": 0,
              "a/b": 1,
              "c%d": 2,
              "e^f": 3,
              "g|h": 4,
              "i\\j": 5,
              "k\"l": 6,
              " ": 7,
              "m~n": 8
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn the_rfc_string_examples() {
        let doc = example();
        assert_eq!(Pointer::parse("").unwrap().get(&doc), Some(&doc));
        let cases: [(&str, &str); 11] = [
            ("/foo", r#"["bar","baz"]"#),
            ("/foo/0", "\"bar\""),
            ("/", "0"),
            ("/a~1b", "1"),
            ("/c%d", "2"),
            ("/e^f", "3"),
            ("/g|h", "4"),
            ("/i\\j", "5"),
            ("/k\"l", "6"),
            ("/ ", "7"),
            ("/m~0n", "8"),
        ];
        for (pointer, want) in cases {
            let got = Pointer::parse(pointer).unwrap().get(&doc).map(crate::to_string);
            assert_eq!(got.as_deref(), Some(want), "{pointer}");
            assert_eq!(Pointer::parse(pointer).unwrap().to_string(), pointer);
        }
    }

    #[test]
    fn the_rfc_fragment_examples() {
        let doc = example();
        let cases: [(&str, &str); 12] = [
            ("#", ""),
            ("#/foo", r#"["bar","baz"]"#),
            ("#/foo/0", "\"bar\""),
            ("#/", "0"),
            ("#/a~1b", "1"),
            ("#/c%25d", "2"),
            ("#/e%5Ef", "3"),
            ("#/g%7Ch", "4"),
            ("#/i%5Cj", "5"),
            ("#/k%22l", "6"),
            ("#/%20", "7"),
            ("#/m~0n", "8"),
        ];
        for (fragment, want) in cases {
            let p = Pointer::parse_fragment(fragment).unwrap();
            if want.is_empty() {
                assert!(p.is_root());
                continue;
            }
            assert_eq!(p.get(&doc).map(crate::to_string).as_deref(), Some(want), "{fragment}");
            assert_eq!(Pointer::parse_fragment(p.to_fragment().as_str()).unwrap(), p);
        }
    }

    #[test]
    fn bad_pointers() {
        for bad in ["foo", "/~", "/~2", "/a~"] {
            assert_eq!(Pointer::parse(bad).unwrap_err().code(), ErrorCode::InvalidPointer, "{bad}");
        }
        assert!(Pointer::parse_fragment("/a").is_err());
        assert!(Pointer::parse_fragment("#/%zz").is_err());
        assert!(Pointer::parse_fragment("#/%ff").is_err());
    }

    #[test]
    fn array_indices() {
        let doc = parse("[10, 20]").unwrap();
        assert_eq!(Pointer::parse("/1").unwrap().get(&doc), Some(&Value::from(20)));
        for missing in ["/2", "/01", "/-", "/-1", "/1.0", "/x", "/99999999999999999999999"] {
            assert_eq!(Pointer::parse(missing).unwrap().get(&doc), None, "{missing}");
        }
        assert_eq!(Pointer::parse("/0/x").unwrap().get(&doc), None);
    }

    #[test]
    fn changing_through_a_pointer() {
        let mut doc = parse(r#"{"a": [{"b": 1}]}"#).unwrap();
        if let Some(v) = Pointer::parse("/a/0/b").unwrap().get_mut(&mut doc) {
            *v = Value::from("changed");
        }
        assert_eq!(crate::to_string(&doc), r#"{"a":[{"b":"changed"}]}"#);
    }

    #[test]
    fn relations() {
        let a = Pointer::parse("/a").unwrap();
        let ab = Pointer::parse("/a/b").unwrap();
        assert!(ab.is_inside(&a));
        assert!(!a.is_inside(&a));
        assert!(!a.is_inside(&ab));
        assert!(ab.is_inside(&Pointer::root()));
        let (parent, last) = ab.split_last().unwrap();
        assert_eq!((parent, last), (a.clone(), "b"));
        assert_eq!(a.join("x/y").to_string(), "/a/x~1y");
    }
}
