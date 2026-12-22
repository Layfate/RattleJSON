//! A flat encoding of a document, for bindings to build their language's own
//! values from in one call, and to write them back.
//!
//! It is a list of events. Each is one byte, and those with a text follow it
//! by the text's length as a little-endian `u32` and then its UTF-8 bytes:
//!
//! | Byte | Event | Text |
//! |---|---|---|
//! | 0, 1, 2 | `null`, `false`, `true` | |
//! | 3 | A number | Its digits, as written |
//! | 4 | A string | The string, unescaped |
//! | 5 | A key, before its value's events | The key, unescaped |
//! | 6, 7 | `[`, `]` | |
//! | 8, 9 | `{`, `}` | |

use super::*;

const NULL: u8 = 0;
const FALSE: u8 = 1;
const TRUE: u8 = 2;
const NUMBER: u8 = 3;
const STRING: u8 = 4;
const KEY: u8 = 5;
const BEGIN_ARRAY: u8 = 6;
const END_ARRAY: u8 = 7;
const BEGIN_OBJECT: u8 = 8;
const END_OBJECT: u8 = 9;

pub(crate) fn encode(json: &[u8], options: &Options) -> Result<Vec<u8>, Error> {
    let mut out = Vec::with_capacity(json.len());
    let mut reader = Reader::with_options(json, options.clone());
    while let Some(event) = reader.next_event()? {
        match event {
            Event::Null => out.push(NULL),
            Event::Bool(false) => out.push(FALSE),
            Event::Bool(true) => out.push(TRUE),
            Event::Number(number) => push_text(&mut out, NUMBER, number.as_str())?,
            Event::String(text) => push_text(&mut out, STRING, text.as_str())?,
            Event::Key(text) => push_text(&mut out, KEY, text.as_str())?,
            Event::BeginArray => out.push(BEGIN_ARRAY),
            Event::EndArray => out.push(END_ARRAY),
            Event::BeginObject => out.push(BEGIN_OBJECT),
            Event::EndObject => out.push(END_OBJECT),
        }
    }
    Ok(out)
}

fn push_text(out: &mut Vec<u8>, tag: u8, text: &str) -> Result<(), Error> {
    let len = match u32::try_from(text.len()) {
        Ok(len) => len,
        Err(_) => return Err(Error::new(ErrorCode::StringLimit)),
    };
    out.push(tag);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

fn malformed(detail: &str) -> Error {
    Error::new(ErrorCode::ExpectedValue).with_detail(detail)
}

/// Takes `count` bytes off the front of `data`.
fn take<'a>(data: &mut &'a [u8], count: usize) -> Result<&'a [u8], Error> {
    if count > data.len() {
        return Err(malformed("the events stop in the middle of one"));
    }
    let (taken, rest) = data.split_at(count);
    *data = rest;
    Ok(taken)
}

fn take_text<'a>(data: &mut &'a [u8]) -> Result<&'a str, Error> {
    let mut len: usize = 0;
    for (i, byte) in take(data, 4)?.iter().enumerate() {
        len |= usize::from(*byte) << (8 * i);
    }
    utf8(take(data, len)?)
}

enum Open {
    Array(Vec<Value>),
    Object(Object, Option<String>),
}

/// Reads one value, checking everything: the events come from outside.
pub(crate) fn decode(mut data: &[u8]) -> Result<Value, Error> {
    let mut stack: Vec<Open> = Vec::new();
    let max_depth = Options::default().limits.max_depth;
    loop {
        // Dropping a value recurses, so its depth has to have a limit.
        if stack.len() > max_depth {
            return Err(Error::new(ErrorCode::DepthLimit));
        }
        let tag = take(&mut data, 1)?[0];
        let done = match tag {
            NULL => Value::Null,
            FALSE => Value::Bool(false),
            TRUE => Value::Bool(true),
            NUMBER => {
                let digits = take_text(&mut data)?;
                match Number::parse(digits) {
                    Some(number) => Value::Number(number),
                    None => return Err(Error::new(ErrorCode::InvalidNumber).with_detail(digits)),
                }
            }
            STRING => Value::String(String::from(take_text(&mut data)?)),
            KEY => {
                let key = take_text(&mut data)?;
                match stack.last_mut() {
                    Some(Open::Object(_, next)) if next.is_none() => *next = Some(String::from(key)),
                    _ => return Err(malformed("a key outside an object, or after another key")),
                }
                continue;
            }
            BEGIN_ARRAY => {
                stack.push(Open::Array(Vec::new()));
                continue;
            }
            BEGIN_OBJECT => {
                stack.push(Open::Object(Object::new(), None));
                continue;
            }
            END_ARRAY => match stack.pop() {
                Some(Open::Array(items)) => Value::Array(items),
                _ => return Err(malformed("an array's end without its start")),
            },
            END_OBJECT => match stack.pop() {
                Some(Open::Object(object, None)) => Value::Object(object),
                _ => return Err(malformed("an object's end without its start, or after a key")),
            },
            _ => return Err(malformed("an unknown event")),
        };
        match stack.last_mut() {
            None => {
                if !data.is_empty() {
                    return Err(Error::new(ErrorCode::TrailingContent));
                }
                return Ok(done);
            }
            Some(Open::Array(items)) => items.push(done),
            Some(Open::Object(object, next)) => match next.take() {
                Some(key) => object.push(key, done),
                None => return Err(malformed("a member without a key")),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip() {
        for text in
            ["null", "-1.50e3", "\"é\\n\"", "[]", "{}", r#"{"a":[1,{"b":null}],"":[true,false,[]]}"#, "[[[[\"x\"]]]]"]
        {
            let data = encode(text.as_bytes(), &Options::default()).unwrap();
            assert_eq!(to_string(&decode(&data).unwrap()), text);
        }
    }

    #[test]
    fn bad_events_are_errors() {
        let bad: [&[u8]; 14] = [
            b"",
            &[10],
            &[7],
            &[9],
            &[6],
            &[8, 0],
            &[8, 5, 0, 0, 0, 0, 9],
            &[8, 5, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 9],
            &[5, 0, 0, 0, 0],
            &[6, 9],
            &[0, 0],
            &[4, 255, 255, 255, 255, 1],
            &[4, 1, 0, 0, 0, 0xFF],
            &[3, 2, 0, 0, 0, b'0', b'1'],
        ];
        for data in bad {
            assert!(decode(data).is_err(), "{data:?}");
        }
        assert_eq!(decode(&[BEGIN_ARRAY; 1_000_000]).unwrap_err().code(), ErrorCode::DepthLimit);
    }
}
