//! The public API as a user meets it: accessors, conversions, options and
//! messages.

use rattlejson::repair::{FixKind, repair};
use rattlejson::{
    DuplicateKeys, ErrorCode, Event, Limits, LoneSurrogates, Number, Object, Options, Position, Reader, Value,
    WriteOptions, frame, locate, parse, parse_bytes, parse_reader, to_string, to_string_with, validate,
};

#[test]
fn value_accessors() {
    let mut v =
        parse(r#"{"s": "x", "n": -3, "u": 18446744073709551615, "f": 0.5, "b": false, "a": [null], "o": {}}"#).unwrap();
    assert_eq!(v.get("s").and_then(Value::as_str), Some("x"));
    assert_eq!(v.get("n").and_then(Value::as_i64), Some(-3));
    assert_eq!(v.get("n").and_then(Value::as_u64), None);
    assert_eq!(v.get("u").and_then(Value::as_u64), Some(u64::MAX));
    assert_eq!(v.get("f").and_then(Value::as_f64), Some(0.5));
    assert_eq!(v.get("b").and_then(Value::as_bool), Some(false));
    assert_eq!(v.get("n").and_then(Value::as_number).map(Number::as_str), Some("-3"));
    assert!(v.get("a").and_then(|a| a.at(0)).map(Value::is_null).unwrap_or(false));
    assert_eq!(v.get("o").and_then(Value::as_object).map(Object::len), Some(0));
    assert_eq!(v.get("a").and_then(Value::as_array).map(Vec::len), Some(1));
    for (key, kind) in [("s", "string"), ("n", "number"), ("b", "boolean"), ("a", "array"), ("o", "object")] {
        assert_eq!(v.get(key).map(Value::kind), Some(kind));
    }
    assert_eq!(Value::Null.kind(), "null");

    // Wrong kinds give None.
    let s = Value::from("text");
    assert_eq!(s.as_bool(), None);
    assert_eq!(s.as_number(), None);
    assert_eq!(s.as_i64(), None);
    assert_eq!(s.as_u64(), None);
    assert_eq!(s.as_f64(), None);
    assert_eq!(s.as_array(), None);
    assert_eq!(s.as_object(), None);
    assert_eq!(s.get("k"), None);
    assert_eq!(s.at(0), None);
    assert_eq!(Value::Null.as_str(), None);
    assert_eq!(v.pointer("no slash"), None);
    assert_eq!(v.pointer_mut("no slash"), None);

    // Changing things.
    if let Some(items) = v.get("a").cloned().as_mut().and_then(Value::as_array_mut) {
        items.push(Value::from(1));
        assert_eq!(items.len(), 2);
    }
    if let Some(o) = v.as_object_mut() {
        o.insert("new", true);
    }
    if let Some(target) = v.pointer_mut("/s") {
        *target = Value::from("y");
    }
    assert_eq!(v.pointer("/s").and_then(Value::as_str), Some("y"));
    assert!(Value::from(1).as_array_mut().is_none());
    assert!(Value::from(1).as_object_mut().is_none());
    let mut taken = Value::from("gone");
    assert_eq!(taken.take(), Value::from("gone"));
    assert!(taken.is_null());
}

#[test]
fn conversions_into_values() {
    let built: Value = vec![Value::from(1u8), Value::from(-2i16), Value::from(3u32), Value::from(4i128)].into();
    assert_eq!(built.to_string(), "[1,-2,3,4]");
    let collected: Value = ["a", "b"].into_iter().collect();
    assert_eq!(collected.to_string(), r#"["a","b"]"#);
    assert_eq!(Value::from(String::from("s")).to_string(), "\"s\"");
    assert_eq!(Value::from(Some(true)).to_string(), "true");
    assert_eq!(Value::from(Number::from(7usize)).to_string(), "7");
    assert_eq!(Value::from(Object::new()).to_string(), "{}");
    assert_eq!(Value::from(f64::INFINITY), Value::Null);
    assert_eq!(Value::default(), Value::Null);
    assert_eq!(format!("{:?}", Number::from(5)), "Number(5)");
    assert_eq!(Number::from(5).to_string(), "5");
    assert!(Number::from(-5).is_negative());
    assert!(!Number::parse("-0").unwrap().is_negative());
    assert_eq!(Number::from_f64(f64::NAN), None);
}

#[test]
fn objects() {
    let mut o = Object::with_capacity(4);
    assert!(o.is_empty());
    o.insert("a", 1);
    o.insert("b", 2);
    assert!(o.contains_key("a"));
    assert_eq!(o.position("b"), Some(1));
    if let Some(v) = o.get_mut("a") {
        *v = Value::from(10);
    }
    for member in o.iter_mut() {
        member.1 = Value::from(member.1.as_i64().unwrap_or(0) + 1);
    }
    let values: Vec<i64> = o.values().filter_map(Value::as_i64).collect();
    assert_eq!(values, [11, 3]);
    assert_eq!(o.as_slice().len(), 2);
    let borrowed: Vec<&str> = (&o).into_iter().map(|m| m.0.as_str()).collect();
    assert_eq!(borrowed, ["a", "b"]);
    assert!(!o.has_duplicate_keys());
    assert_eq!(o.remove("missing"), None);
    let owned: Vec<(String, Value)> = o.clone().into_iter().collect();
    assert_eq!(owned.len(), 2);
    assert_eq!(Object::from(o.clone().into_vec()), o);
    assert_eq!(o.get_mut("missing"), None);
}

#[test]
fn errors_explain_themselves() {
    let source = b"{\"a\": [1,]}";
    let e = parse_bytes(source).unwrap_err();
    assert_eq!(e.code(), ErrorCode::TrailingComma);
    assert_eq!(e.code().to_string(), "trailing-comma");
    assert_eq!(e.offset(), 8);
    assert_eq!(e.position(), Some(Position { offset: 8, line: 1, column: 9 }));
    assert_eq!(e.found(), None);
    assert_eq!(e.detail(), None);
    assert!(e.hint().is_some());
    assert!(e.frame(source).contains('^'));
    assert_eq!(e.to_string(), "trailing comma at line 1, column 9");
    let boxed: Box<dyn std::error::Error> = Box::new(e);
    assert!(!boxed.to_string().is_empty());

    let detailed = parse_with_strict(b"{\"k\": 1, \"k\": 2}").unwrap_err();
    assert_eq!(detailed.detail(), Some("\"k\""));
    assert_eq!(detailed.message(), "duplicate key: \"k\"");

    // Errors without a place.
    let plain = rattlejson::Error::new(ErrorCode::InvalidPatch);
    assert_eq!((plain.line(), plain.column(), plain.offset()), (0, 0, 0));
    assert_eq!(plain.frame(b"x"), "");
    assert_eq!(plain.to_string(), "invalid JSON Patch");

    // Every code has a summary, and names are kebab-case.
    for code in [
        ErrorCode::EmptyInput,
        ErrorCode::UnexpectedEnd,
        ErrorCode::ExpectedValue,
        ErrorCode::ExpectedKey,
        ErrorCode::ExpectedColon,
        ErrorCode::ExpectedCommaOrBracket,
        ErrorCode::ExpectedCommaOrBrace,
        ErrorCode::TrailingComma,
        ErrorCode::TrailingContent,
        ErrorCode::InvalidLiteral,
        ErrorCode::InvalidNumber,
        ErrorCode::UnterminatedString,
        ErrorCode::ControlCharacter,
        ErrorCode::InvalidEscape,
        ErrorCode::InvalidUnicodeEscape,
        ErrorCode::LoneSurrogate,
        ErrorCode::InvalidUtf8,
        ErrorCode::DuplicateKey,
        ErrorCode::DepthLimit,
        ErrorCode::StringLimit,
        ErrorCode::NumberLimit,
        ErrorCode::InputLimit,
        ErrorCode::Io,
        ErrorCode::InvalidPointer,
        ErrorCode::PointerNotFound,
        ErrorCode::InvalidPatch,
        ErrorCode::PatchFailed,
        ErrorCode::TestFailed,
        ErrorCode::NumberOutOfRange,
        ErrorCode::Unrepairable,
    ] {
        assert!(!code.summary().is_empty());
        assert!(code.name().bytes().all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit()), "{code}");
        let _ = code.hint();
    }
}

fn parse_with_strict(bytes: &[u8]) -> rattlejson::Result<Value> {
    rattlejson::parse_with(bytes, &Options::strict())
}

#[test]
fn messages_for_common_mistakes() {
    let cases: [(&str, &str); 4] = [
        ("['a']", "strings must be in double quotes"),
        ("[True]", "the literals are true, false and null"),
        ("[+1]", "a number starts with a digit or '-'"),
        ("[01]", "leading zeros are not allowed"),
    ];
    for (text, detail) in cases {
        let e = parse(text).unwrap_err();
        assert!(e.detail().unwrap_or_default().starts_with(detail), "{text}: {e}");
    }
    let e = parse("[\u{7}]").unwrap_err();
    assert_eq!(e.message(), "expected a value, found U+0007");
}

#[test]
fn locating_offsets() {
    let text = "ab\r\ncd\né";
    assert_eq!(locate(text.as_bytes(), 0), Position::START);
    assert_eq!(locate(text.as_bytes(), 5), Position { offset: 5, line: 2, column: 2 });
    assert_eq!(locate(text.as_bytes(), 999).line, 3);
    let shown = frame(b"line one\r\nline two", Position { offset: 0, line: 2, column: 6 }, "here");
    assert_eq!(shown, "  1 | line one\n> 2 | line two\n    |      ^ here\n");
    assert_eq!(frame(b"x", Position { offset: 0, line: 9, column: 1 }, "nowhere"), "");
}

#[test]
fn options_build_up() {
    let o = Options::default()
        .with_limits(Limits::untrusted())
        .with_duplicate_keys(DuplicateKeys::Keep)
        .with_lone_surrogates(LoneSurrogates::Replace)
        .with_multiple_values(true);
    assert_eq!(o.limits, Limits::untrusted());
    assert_eq!(o.duplicate_keys, DuplicateKeys::Keep);
    assert_eq!(Options::untrusted().duplicate_keys, DuplicateKeys::Error);
    assert_eq!(Limits::none().max_depth, usize::MAX);
    let untrusted = Options::untrusted();
    assert_eq!(validate(&vec![b' '; 17 << 20], &untrusted).unwrap_err().code(), ErrorCode::InputLimit);
}

#[test]
fn readers() {
    assert_eq!(parse_reader(&b"  "[..], &Options::default()).unwrap_err().code(), ErrorCode::EmptyInput);
    assert_eq!(parse_reader(&b"[1] 2"[..], &Options::default()).unwrap_err().code(), ErrorCode::TrailingContent);
    assert_eq!(parse_reader(&b"{\"a\":1}"[..], &Options::default()).unwrap().to_string(), "{\"a\":1}");

    let mut reader = Reader::from_slice(b"{\"a\": [1]}", Options::default());
    assert_eq!(reader.options().limits, Limits::default());
    let events: Vec<Event> = (&mut reader).map(|e| e.unwrap()).collect();
    assert_eq!(events.len(), 6);
    assert_eq!(reader.depth(), 0);
    assert_eq!(reader.position().offset, 10);
    assert_eq!(reader.event_position().column, 10);

    // Inside an object, next_value wants keys read first.
    let mut reader = Reader::new(&b"{\"a\": 1}"[..]);
    assert_eq!(reader.next_event().unwrap(), Some(Event::BeginObject));
    assert_eq!(reader.next_value().unwrap_err().code(), ErrorCode::ExpectedValue);

    // An iterator stops after its error.
    let mut broken = Reader::new(&b"[1,,]"[..]);
    let items: Vec<_> = (&mut broken).collect();
    assert_eq!(items.len(), 3);
    assert!(items[2].is_err());
    assert!(broken.next().is_none());

    // Read errors become Io errors.
    struct Failing;
    impl std::io::Read for Failing {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("disk on fire"))
        }
    }
    let e = parse_reader(Failing, &Options::default()).unwrap_err();
    assert_eq!(e.code(), ErrorCode::Io);
    assert_eq!(e.detail(), Some("disk on fire"));
}

#[test]
fn writing_options() {
    let v = parse(r#"{"b": "é", "a": [1, {}]}"#).unwrap();
    assert_eq!(to_string_with(&v, &WriteOptions::compact()), to_string(&v));
    let all = WriteOptions { indent: Some(String::from(" ")), ascii_only: true, sort_keys: true };
    assert_eq!(to_string_with(&v, &all), "{\n \"a\": [\n  1,\n  {}\n ],\n \"b\": \"\\u00e9\"\n}");
}

#[test]
fn every_fix_kind_is_named() {
    let kinds = [
        FixKind::ByteOrderMark,
        FixKind::CodeFence,
        FixKind::Comment,
        FixKind::Whitespace,
        FixKind::TrailingComma,
        FixKind::ExtraComma,
        FixKind::MissingComma,
        FixKind::MissingColon,
        FixKind::SingleQuotes,
        FixKind::SmartQuotes,
        FixKind::UnquotedKey,
        FixKind::UnquotedString,
        FixKind::PythonLiteral,
        FixKind::Undefined,
        FixKind::NonFiniteNumber,
        FixKind::NumberFormat,
        FixKind::ControlCharacter,
        FixKind::InvalidEscape,
        FixKind::UnclosedString,
        FixKind::UnclosedContainer,
        FixKind::MismatchedBracket,
        FixKind::StrayBracket,
        FixKind::MissingValue,
        FixKind::TruncatedLiteral,
    ];
    let mut names: Vec<&str> = kinds.iter().map(|k| k.name()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), kinds.len());
    assert!(kinds.iter().all(|k| !k.summary().is_empty()));
    // A few kinds the other tests don't reach.
    let r = repair("{a: undefined, \u{201C}b\u{201D}: [Infinity]}").unwrap();
    assert_eq!(r.text, "{\"a\": null, \"b\": [null]}");
    let found: Vec<FixKind> = r.fixes.iter().map(|f| f.kind).collect();
    assert!(found.contains(&FixKind::Undefined));
    assert!(found.contains(&FixKind::SmartQuotes));
    assert!(found.contains(&FixKind::NonFiniteNumber));
    assert_eq!(repair_text("[\"x\"y]"), "[\"x\",\"y\"]");
}

fn repair_text(text: &str) -> String {
    repair(text).map(|r| r.text).unwrap_or_default()
}

#[test]
fn repair_guards() {
    use rattlejson::repair::{repair_bytes, repair_with};
    let e = repair_bytes(b"[\"\xff\"]", &Limits::default()).unwrap_err();
    assert_eq!((e.code(), e.offset()), (ErrorCode::InvalidUtf8, 2));
    let small = Limits { max_input_bytes: 4, ..Limits::default() };
    assert_eq!(repair_with("[1, 2, 3]", &small).unwrap_err().code(), ErrorCode::InputLimit);
    let deep = "[".repeat(5_000);
    assert_eq!(repair_with(deep.as_str(), &Limits::none()).unwrap_err().code(), ErrorCode::DepthLimit);
    // A backslash before an unknown letter is kept as a literal backslash.
    assert_eq!(repair_text(r#"["a\qb"]"#), r#"["a\\qb"]"#);
}
