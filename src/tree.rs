//! Building values from events.
//!
//! Like the reader, this keeps its own stack instead of recursing, so the
//! depth of the input never touches the call stack.

use std::collections::HashMap;
use std::io::Read;

use crate::error::{Error, ErrorCode};
use crate::options::{DuplicateKeys, Options};
use crate::{Event, Object, Reader, Result, Value};

/// Past this many members, an object being built under `First` or `Last`
/// gets an index of its keys, so that repeated lookups stay fast.
const INDEX_FROM: usize = 16;

enum Open {
    Array(Vec<Value>),
    Object(Building),
}

struct Building {
    object: Object,
    key: Option<String>,
    index: Option<HashMap<String, usize>>,
}

impl Building {
    fn add(&mut self, key: String, value: Value, rule: DuplicateKeys) {
        match rule {
            DuplicateKeys::Error | DuplicateKeys::Keep => {
                // The reader has refused repeats already under `Error`.
                self.object.push(key, value);
            }
            DuplicateKeys::First | DuplicateKeys::Last => {
                let found = self.find(key.as_str());
                match found {
                    Some(i) => {
                        if rule == DuplicateKeys::Last {
                            self.object.members_mut()[i].1 = value;
                        }
                    }
                    None => {
                        let i = self.object.len();
                        if let Some(index) = &mut self.index {
                            index.insert(key.clone(), i);
                        }
                        self.object.push(key, value);
                        if self.index.is_none() && self.object.len() >= INDEX_FROM {
                            self.build_index();
                        }
                    }
                }
            }
        }
    }

    fn find(&self, key: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(key).copied(),
            None => self.object.position(key),
        }
    }

    fn build_index(&mut self) {
        let mut index = HashMap::with_capacity(self.object.len().saturating_mul(2));
        let mut i = 0;
        for member in self.object.iter() {
            index.entry(member.0.clone()).or_insert(i);
            i += 1;
        }
        self.index = Some(index);
    }
}

/// Parses exactly one value from bytes.
pub(crate) fn parse_slice(bytes: &[u8], options: &Options) -> Result<Value> {
    let mut single = options.clone();
    single.multiple_values = false;
    let mut reader = Reader::from_slice(bytes, single);
    let first = match reader.next_event()? {
        Some(e) => e,
        None => return Err(Error::at(ErrorCode::EmptyInput, Reader::position(&reader))),
    };
    let value = build(&mut reader, first, options.duplicate_keys)?;
    reader.finish()?;
    Ok(value)
}

/// Builds the value that starts with `first`, reading the rest of it.
pub(crate) fn build<R: Read>(reader: &mut Reader<R>, first: Event, rule: DuplicateKeys) -> Result<Value> {
    let mut stack: Vec<Open> = Vec::new();
    let mut event = first;
    loop {
        let done = match event {
            Event::BeginArray => {
                stack.push(Open::Array(Vec::new()));
                None
            }
            Event::BeginObject => {
                stack.push(Open::Object(Building { object: Object::new(), key: None, index: None }));
                None
            }
            Event::Key(k) => {
                if let Some(Open::Object(b)) = stack.last_mut() {
                    b.key = Some(k);
                }
                None
            }
            Event::EndArray | Event::EndObject => match stack.pop() {
                Some(Open::Array(items)) => Some(Value::Array(items)),
                Some(Open::Object(b)) => Some(Value::Object(b.object)),
                None => return Err(Error::at(ErrorCode::ExpectedValue, reader.event_position())),
            },
            Event::String(s) => Some(Value::String(s)),
            Event::Number(n) => Some(Value::Number(n)),
            Event::Bool(b) => Some(Value::Bool(b)),
            Event::Null => Some(Value::Null),
        };
        if let Some(value) = done {
            match stack.last_mut() {
                None => return Ok(value),
                Some(Open::Array(items)) => items.push(value),
                Some(Open::Object(b)) => {
                    let key = b.key.take().unwrap_or_default();
                    b.add(key, value, rule);
                }
            }
        }
        event = match reader.next_event()? {
            Some(e) => e,
            None => return Err(Error::at(ErrorCode::UnexpectedEnd, Reader::position(reader))),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_with;

    fn with_rule(text: &str, rule: DuplicateKeys) -> Result<Value> {
        parse_with(text.as_bytes(), &Options::default().with_duplicate_keys(rule))
    }

    #[test]
    fn repeated_keys() {
        let text = r#"{"a": 1, "b": 2, "a": 3}"#;
        assert_eq!(with_rule(text, DuplicateKeys::Last).unwrap().to_string(), r#"{"a":3,"b":2}"#);
        assert_eq!(with_rule(text, DuplicateKeys::First).unwrap().to_string(), r#"{"a":1,"b":2}"#);
        assert_eq!(with_rule(text, DuplicateKeys::Keep).unwrap().to_string(), r#"{"a":1,"b":2,"a":3}"#);
        assert_eq!(with_rule(text, DuplicateKeys::Error).unwrap_err().code(), ErrorCode::DuplicateKey);
    }

    #[test]
    fn repeated_keys_in_large_objects() {
        let mut text = String::from("{");
        for i in 0..100 {
            text.push_str(format!("\"k{i}\": {i}, ").as_str());
        }
        text.push_str("\"k5\": \"last\", \"k70\": \"last\"}");
        let v = with_rule(text.as_str(), DuplicateKeys::Last).unwrap();
        assert_eq!(v.as_object().map(Object::len), Some(100));
        assert_eq!(v.get("k5").and_then(Value::as_str), Some("last"));
        assert_eq!(v.get("k70").and_then(Value::as_str), Some("last"));
        let v = with_rule(text.as_str(), DuplicateKeys::First).unwrap();
        assert_eq!(v.get("k70").and_then(Value::as_i64), Some(70));
    }

    #[test]
    fn deep_nesting_does_not_recurse() {
        let depth = 100_000;
        let mut text = "[".repeat(depth);
        text.push_str("]".repeat(depth).as_str());
        let options = Options::default().with_limits(crate::Limits::none());
        let mut v = parse_with(text.as_bytes(), &options).unwrap();
        // Take it apart by hand: dropping it whole would recurse.
        let mut levels = 0;
        loop {
            let inner = match v.as_array_mut() {
                Some(items) => items.pop(),
                None => None,
            };
            match inner {
                Some(next) => {
                    v = next;
                    levels += 1;
                }
                None => break,
            }
        }
        assert_eq!(levels, depth - 1);
    }
}
