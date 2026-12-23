//! The examples in the README and docs/GUIDE.md, so that what they promise stays true.

use rattlejson::patch::{Patch, diff};
use rattlejson::repair::repair;
use rattlejson::{DuplicateKeys, Event, Limits, Options, Reader, Value, parse, parse_with, to_string};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn quick_start() -> Result<()> {
    let value = parse(r#"{"id": 12345678901234567890, "tags": ["a", "b"]}"#)?;
    assert_eq!(value.pointer("/tags/1").and_then(Value::as_str), Some("b"));
    assert_eq!(value.get("id").and_then(Value::as_u64), Some(12345678901234567890));
    assert_eq!(to_string(&value), r#"{"id":12345678901234567890,"tags":["a","b"]}"#);
    Ok(())
}

#[test]
fn errors() {
    let source = "{\n  \"tags\": [\"a\", \"b\",]\n}";
    let error = parse(source).unwrap_err();
    assert_eq!(error.code().name(), "trailing-comma");
    assert_eq!((error.line(), error.column()), (2, 20));
    assert_eq!(
        error.frame(source.as_bytes()),
        "  1 | {\n> 2 |   \"tags\": [\"a\", \"b\",]\n    |                    ^ trailing comma\n"
    );
    assert_eq!(error.hint(), Some("JSON doesn't allow a comma after the last element; remove it"));
}

#[test]
fn options() -> Result<()> {
    let bytes = br#"{"a": 1}"#;
    parse_with(bytes, &Options::untrusted())?;
    let custom = Options::default()
        .with_duplicate_keys(DuplicateKeys::First)
        .with_limits(Limits { max_depth: 32, ..Limits::default() });
    assert_eq!(parse_with(br#"{"a": 1, "a": 2}"#, &custom)?.to_string(), r#"{"a":1}"#);
    Ok(())
}

#[test]
fn streaming() -> Result<()> {
    let mut reader = Reader::new(&br#"[{"id": 1}, {"id": 2}]"#[..]);
    assert_eq!(reader.next_event()?, Some(Event::BeginArray));
    let mut ids = Vec::new();
    while let Some(item) = reader.next_value()? {
        ids.push(item.get("id").map(Value::to_string).unwrap_or_default());
    }
    assert_eq!(ids, ["1", "2"]);
    Ok(())
}

#[test]
fn pointer_patch_and_diff() -> Result<()> {
    let mut doc = parse(r#"{"name": "Ada", "tags": ["a"]}"#)?;
    let patch = Patch::parse(
        r#"[
        {"op": "test", "path": "/name", "value": "Ada"},
        {"op": "add", "path": "/tags/-", "value": "b"}
    ]"#,
    )?;
    patch.apply(&mut doc)?;
    assert_eq!(doc.to_string(), r#"{"name":"Ada","tags":["a","b"]}"#);

    let before = parse(r#"{"a": 1, "b": [1]}"#)?;
    let after = parse(r#"{"a": 2, "b": [1, 2]}"#)?;
    assert_eq!(
        diff(&before, &after).to_value().to_string(),
        r#"[{"op":"replace","path":"/a","value":2},{"op":"add","path":"/b/1","value":2}]"#
    );
    Ok(())
}

#[test]
fn canonical() -> Result<()> {
    let canonical = rattlejson::canonical::canonicalize(br#"{"b": 1.50, "a": "\u00e9"}"#)?;
    assert_eq!(canonical, r#"{"a":"é","b":1.5}"#);
    Ok(())
}

#[test]
fn repairing() -> Result<()> {
    let repaired = repair("```json\n{name: 'Ada', tags: ['a',], active: True,}\n```")?;
    assert_eq!(repaired.text, "{\"name\": \"Ada\", \"tags\": [\"a\"], \"active\": true}\n");
    Ok(())
}

#[test]
fn lossless_and_equal_by_value() -> Result<()> {
    let n = parse("0.1000000000000000055511151231257827")?;
    assert_eq!(n.to_string(), "0.1000000000000000055511151231257827");
    assert_eq!(parse("1")?, parse("1.0")?);
    assert_eq!(parse("1")?, parse("10e-1")?);
    // A million brackets are an error, not a crash.
    assert!(parse("[".repeat(1_000_000).as_str()).is_err());
    Ok(())
}
