//! Writing values as JSON text.
//!
//! The writer keeps its own stack, like the reader, so a deep value can't
//! overflow the call stack while it is written.

use std::cmp::Ordering;

use crate::error::{Error, ErrorCode};
use crate::{Result, Value, number, unicode};

/// How to write JSON.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct WriteOptions {
    /// The indentation of each level, such as two spaces or a tab. `None`
    /// writes everything on one line with no spaces.
    pub indent: Option<String>,
    /// Escape every character outside ASCII as `\uXXXX`.
    pub ascii_only: bool,
    /// Write object members sorted by key (in UTF-16 order, as RFC 8785 does).
    pub sort_keys: bool,
}

impl WriteOptions {
    /// Compact output: one line, no spaces.
    pub fn compact() -> WriteOptions {
        WriteOptions::default()
    }

    /// Indented output, `width` spaces per level.
    pub fn pretty(width: usize) -> WriteOptions {
        WriteOptions { indent: Some(" ".repeat(width)), ..WriteOptions::default() }
    }
}

/// Compact JSON: `{"a":[1,2]}`. Numbers keep the digits they were parsed
/// with.
pub fn to_string(value: &Value) -> String {
    to_string_with(value, &WriteOptions::default())
}

/// JSON indented by two spaces.
pub fn to_string_pretty(value: &Value) -> String {
    to_string_with(value, &WriteOptions::pretty(2))
}

/// JSON written with the given options.
pub fn to_string_with(value: &Value, options: &WriteOptions) -> String {
    let mut out = String::new();
    let style = Style {
        indent: options.indent.as_deref(),
        ascii_only: options.ascii_only,
        sort_keys: options.sort_keys,
        canonical: false,
    };
    // Only canonical output can fail.
    let _ = write(&mut out, value, &style);
    out
}

/// What `write` does.
pub(crate) struct Style<'a> {
    pub(crate) indent: Option<&'a str>,
    pub(crate) ascii_only: bool,
    pub(crate) sort_keys: bool,
    /// RFC 8785: numbers respelled as JavaScript does, repeated keys refused.
    pub(crate) canonical: bool,
}

enum Frame<'a> {
    Array { items: &'a [Value], next: usize },
    Object { members: &'a [(String, Value)], order: Option<Vec<usize>>, next: usize },
}

pub(crate) fn write<'v>(out: &mut String, root: &'v Value, style: &Style<'_>) -> Result<()> {
    let mut stack: Vec<Frame<'v>> = Vec::new();
    open_or_scalar(out, root, style, &mut stack)?;
    loop {
        let depth = stack.len();
        let step = match stack.last_mut() {
            None => return Ok(()),
            Some(Frame::Array { items, next }) => {
                // Copy the slice out, so the item borrows the value, not the stack.
                let items: &'v [Value] = *items;
                if *next < items.len() {
                    let item = &items[*next];
                    *next += 1;
                    Some((None, item, *next == 1))
                } else {
                    None
                }
            }
            Some(Frame::Object { members, order, next }) => {
                let members: &'v [(String, Value)] = *members;
                if *next < members.len() {
                    let index = match order {
                        Some(o) => o[*next],
                        None => *next,
                    };
                    *next += 1;
                    let member = &members[index];
                    Some((Some(member.0.as_str()), &member.1, *next == 1))
                } else {
                    None
                }
            }
        };
        match step {
            Some((key, value, first)) => {
                if !first {
                    out.push(',');
                }
                newline(out, style, depth);
                if let Some(k) = key {
                    write_string(out, k, style.ascii_only);
                    out.push(':');
                    if style.indent.is_some() {
                        out.push(' ');
                    }
                }
                open_or_scalar(out, value, style, &mut stack)?;
            }
            None => {
                let array = matches!(stack.pop(), Some(Frame::Array { .. }));
                newline(out, style, stack.len());
                out.push(if array { ']' } else { '}' });
            }
        }
    }
}

fn newline(out: &mut String, style: &Style<'_>, depth: usize) {
    if let Some(indent) = style.indent {
        out.push('\n');
        for _ in 0..depth {
            out.push_str(indent);
        }
    }
}

/// Writes a scalar or an empty container whole, or opens a container.
fn open_or_scalar<'a>(out: &mut String, value: &'a Value, style: &Style<'_>, stack: &mut Vec<Frame<'a>>) -> Result<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if style.canonical {
                match number::format_es(n.as_f64()) {
                    Some(text) => out.push_str(text.as_str()),
                    None => {
                        return Err(Error::new(ErrorCode::NumberOutOfRange).with_detail(n.as_str()));
                    }
                }
            } else {
                out.push_str(n.as_str());
            }
        }
        Value::String(s) => write_string(out, s.as_str(), style.ascii_only),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
            } else {
                out.push('[');
                stack.push(Frame::Array { items: items.as_slice(), next: 0 });
            }
        }
        Value::Object(object) => {
            if object.is_empty() {
                out.push_str("{}");
            } else {
                let members = object.as_slice();
                let order =
                    if style.sort_keys || style.canonical { Some(sorted(members, style.canonical)?) } else { None };
                out.push('{');
                stack.push(Frame::Object { members, order, next: 0 });
            }
        }
    }
    Ok(())
}

/// The members' indices in key order. Refuses repeated keys if `unique`.
fn sorted(members: &[(String, Value)], unique: bool) -> Result<Vec<usize>> {
    let mut order: Vec<usize> = (0..members.len()).collect();
    order.sort_by(|a, b| unicode::utf16_cmp(members[*a].0.as_str(), members[*b].0.as_str()));
    if unique {
        let mut i = 1;
        while i < order.len() {
            let before = members[order[i - 1]].0.as_str();
            let here = members[order[i]].0.as_str();
            if unicode::utf16_cmp(before, here) == Ordering::Equal {
                return Err(Error::new(ErrorCode::DuplicateKey).with_detail(format!("{here:?}")));
            }
            i += 1;
        }
    }
    Ok(order)
}

/// Writes a string in double quotes, escaping what JSON requires: `"`,
/// `\` and the control characters U+0000 to U+001F, with the short forms
/// `\b \f \n \r \t` where they exist and `\u00xx` otherwise. This is also
/// exactly what RFC 8785 requires. With `ascii_only`, everything above
/// U+007F is escaped too, as UTF-16 `\uxxxx` units.
pub(crate) fn write_string(out: &mut String, s: &str, ascii_only: bool) {
    out.push('"');
    if ascii_only {
        for c in s.chars() {
            if (c as u32) < 0x80 {
                escape_ascii(out, c);
            } else {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units).iter() {
                    push_unicode_escape(out, *unit);
                }
            }
        }
    } else {
        // Copy runs that need no escape in one go.
        let bytes = s.as_bytes();
        let mut start = 0;
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if b < 0x20 || b == b'"' || b == b'\\' {
                out.push_str(&s[start..i]);
                escape_ascii(out, char::from(b));
                start = i + 1;
            }
            i += 1;
        }
        out.push_str(&s[start..]);
    }
    out.push('"');
}

fn escape_ascii(out: &mut String, c: char) {
    match c {
        '"' => out.push_str("\\\""),
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"),
        '\t' => out.push_str("\\t"),
        '\u{8}' => out.push_str("\\b"),
        '\u{c}' => out.push_str("\\f"),
        _ => {
            if (c as u32) < 0x20 {
                push_unicode_escape(out, c as u16);
            } else {
                out.push(c);
            }
        }
    }
}

fn push_unicode_escape(out: &mut String, unit: u16) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push_str("\\u");
    let mut shift = 12;
    loop {
        let digit = usize::from((unit >> shift) & 0xF);
        out.push(char::from(HEX[digit]));
        if shift == 0 {
            break;
        }
        shift -= 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn compact_and_pretty() {
        let v = parse(r#"{"a": [1, {"b": null}, []], "c": {}, "d": "x"}"#).unwrap();
        assert_eq!(to_string(&v), r#"{"a":[1,{"b":null},[]],"c":{},"d":"x"}"#);
        assert_eq!(
            to_string_pretty(&v),
            "{\n  \"a\": [\n    1,\n    {\n      \"b\": null\n    },\n    []\n  ],\n  \"c\": {},\n  \"d\": \"x\"\n}"
        );
        let tabs = WriteOptions { indent: Some("\t".into()), ..WriteOptions::default() };
        assert_eq!(to_string_with(&parse("[1]").unwrap(), &tabs), "[\n\t1\n]");
    }

    #[test]
    fn escapes() {
        let v = Value::from("q\" b\\ n\n t\t c\u{1} d\u{7f} é 😀 \u{2028}");
        assert_eq!(to_string(&v), "\"q\\\" b\\\\ n\\n t\\t c\\u0001 d\u{7f} é 😀 \u{2028}\"");
        let ascii = WriteOptions { ascii_only: true, ..WriteOptions::default() };
        assert_eq!(to_string_with(&Value::from("é😀"), &ascii), "\"\\u00e9\\ud83d\\ude00\"");
    }

    #[test]
    fn sorted_keys() {
        let v = parse(r#"{"b": 1, "a": {"d": 1, "c": 2}}"#).unwrap();
        let options = WriteOptions { sort_keys: true, ..WriteOptions::default() };
        assert_eq!(to_string_with(&v, &options), r#"{"a":{"c":2,"d":1},"b":1}"#);
    }

    #[test]
    fn round_trips() {
        for text in [r#"{"a":[1,2.50,-0,1e400,"x"],"b":{"c":true,"d":false,"e":null}}"#, "[]", "{}", "\"\"", "0"] {
            assert_eq!(to_string(&parse(text).unwrap()), text);
        }
    }

    #[test]
    fn deep_values_write_without_recursion() {
        let depth = 100_000;
        let mut text = "[".repeat(depth);
        text.push_str("]".repeat(depth).as_str());
        let options = crate::Options::default().with_limits(crate::Limits::none());
        let mut v = crate::parse_with(text.as_bytes(), &options).unwrap();
        assert_eq!(to_string(&v), text);
        // Take it apart by hand: dropping it whole would recurse.
        loop {
            let inner = match v.as_array_mut() {
                Some(items) => items.pop(),
                None => None,
            };
            match inner {
                Some(next) => v = next,
                None => break,
            }
        }
    }
}
