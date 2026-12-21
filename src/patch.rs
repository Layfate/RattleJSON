//! JSON Patch, as RFC 6902 defines it: a list of operations (`add`,
//! `remove`, `replace`, `move`, `copy` and `test`) to apply to a document.
//!
//! A patch is applied all or nothing: if any operation fails, the document
//! is left as it was.
//!
//! ```
//! use rattlejson::{parse, patch::Patch};
//!
//! let mut doc = parse(r#"{"name": "Ada", "tags": ["a"]}"#).unwrap();
//! let patch = Patch::parse(r#"[
//!     {"op": "test", "path": "/name", "value": "Ada"},
//!     {"op": "add", "path": "/tags/-", "value": "b"},
//!     {"op": "replace", "path": "/name", "value": "Ada L."}
//! ]"#).unwrap();
//! patch.apply(&mut doc).unwrap();
//! assert_eq!(doc.to_string(), r#"{"name":"Ada L.","tags":["a","b"]}"#);
//! ```

use crate::error::{Error, ErrorCode};
use crate::pointer::{Pointer, array_index};
use crate::{Object, Result, Value};

/// One operation of a patch.
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    /// Adds a value: a member to an object (replacing one of that name), or
    /// an element to an array (`-` for the end).
    Add {
        /// Where.
        path: Pointer,
        /// What.
        value: Value,
    },
    /// Removes the value at `path`, which must exist.
    Remove {
        /// Where.
        path: Pointer,
    },
    /// Replaces the value at `path`, which must exist.
    Replace {
        /// Where.
        path: Pointer,
        /// The new value.
        value: Value,
    },
    /// Removes the value at `from` and adds it at `path`.
    Move {
        /// Where it comes from.
        from: Pointer,
        /// Where it goes.
        path: Pointer,
    },
    /// Adds a copy of the value at `from` at `path`.
    Copy {
        /// Where it comes from.
        from: Pointer,
        /// Where the copy goes.
        path: Pointer,
    },
    /// Checks that the value at `path` equals `value`, by JSON meaning.
    Test {
        /// Where.
        path: Pointer,
        /// The expected value.
        value: Value,
    },
}

impl Operation {
    /// The operation's name: `add`, `remove` and so on.
    pub fn name(&self) -> &'static str {
        match self {
            Operation::Add { .. } => "add",
            Operation::Remove { .. } => "remove",
            Operation::Replace { .. } => "replace",
            Operation::Move { .. } => "move",
            Operation::Copy { .. } => "copy",
            Operation::Test { .. } => "test",
        }
    }

    /// The operation as a JSON object.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("op", self.name());
        match self {
            Operation::Add { path, value } | Operation::Replace { path, value } | Operation::Test { path, value } => {
                o.insert("path", path.to_string());
                o.insert("value", value.clone());
            }
            Operation::Remove { path } => {
                o.insert("path", path.to_string());
            }
            Operation::Move { from, path } | Operation::Copy { from, path } => {
                o.insert("from", from.to_string());
                o.insert("path", path.to_string());
            }
        }
        Value::Object(o)
    }
}

/// A JSON Patch document: operations applied in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Patch {
    operations: Vec<Operation>,
}

impl Patch {
    /// A patch of the given operations.
    pub fn new(operations: Vec<Operation>) -> Patch {
        Patch { operations }
    }

    /// Reads a patch from JSON text.
    pub fn parse(text: &str) -> Result<Patch> {
        Patch::from_value(&crate::parse(text)?)
    }

    /// Reads a patch from a value: an array of operation objects. Members
    /// that RFC 6902 doesn't define are ignored, as it requires.
    pub fn from_value(value: &Value) -> Result<Patch> {
        let items = match value {
            Value::Array(items) => items,
            _ => return Err(Error::new(ErrorCode::InvalidPatch).with_detail("a patch must be an array of operations")),
        };
        let mut operations = Vec::with_capacity(items.len());
        let mut index = 0;
        for item in items {
            operations.push(read_operation(item).map_err(|e| in_operation(e, index))?);
            index += 1;
        }
        Ok(Patch { operations })
    }

    /// The operations.
    pub fn operations(&self) -> &[Operation] {
        self.operations.as_slice()
    }

    /// The patch as a JSON array.
    pub fn to_value(&self) -> Value {
        Value::Array(self.operations.iter().map(Operation::to_value).collect())
    }

    /// Applies every operation to `doc`, or none of them: on an error, `doc`
    /// is unchanged and the error says which operation failed.
    pub fn apply(&self, doc: &mut Value) -> Result<()> {
        let mut work = doc.clone();
        let mut index = 0;
        for op in &self.operations {
            apply_one(&mut work, op).map_err(|e| in_operation(e, index))?;
            index += 1;
        }
        *doc = work;
        Ok(())
    }
}

/// Applies a patch, given as a value, to `doc`, all or nothing.
pub fn apply(doc: &mut Value, patch: &Value) -> Result<()> {
    Patch::from_value(patch)?.apply(doc)
}

/// A patch that turns `from` into `to`: applying it to `from` gives a value
/// equal to `to`.
///
/// Objects are compared member by member and arrays element by element, so
/// the patch touches only what changed. An element inserted in the middle of
/// an array shows up as changes to every element after it, since this makes
/// no attempt to find the shortest edit.
///
/// ```
/// use rattlejson::{parse, patch::diff};
///
/// let from = parse(r#"{"name": "Ada", "tags": ["a"], "old": 1}"#).unwrap();
/// let to = parse(r#"{"name": "Ada L.", "tags": ["a", "b"]}"#).unwrap();
/// let patch = diff(&from, &to);
/// assert_eq!(
///     patch.to_value().to_string(),
///     r#"[{"op":"replace","path":"/name","value":"Ada L."},{"op":"add","path":"/tags/1","value":"b"},{"op":"remove","path":"/old"}]"#
/// );
/// let mut doc = from.clone();
/// patch.apply(&mut doc).unwrap();
/// assert_eq!(doc, to);
/// ```
pub fn diff(from: &Value, to: &Value) -> Patch {
    let mut operations = Vec::new();
    diff_into(from, to, &Pointer::root(), &mut operations);
    Patch { operations }
}

fn diff_into(from: &Value, to: &Value, path: &Pointer, out: &mut Vec<Operation>) {
    match (from, to) {
        (Value::Object(a), Value::Object(b)) => {
            if a.has_duplicate_keys() || b.has_duplicate_keys() {
                if from != to {
                    out.push(Operation::Replace { path: path.clone(), value: to.clone() });
                }
                return;
            }
            for (key, value) in b.iter() {
                match a.get(key.as_str()) {
                    Some(old) => diff_into(old, value, &path.join(key.clone()), out),
                    None => out.push(Operation::Add { path: path.join(key.clone()), value: value.clone() }),
                }
            }
            for (key, _) in a.iter() {
                if !b.contains_key(key.as_str()) {
                    out.push(Operation::Remove { path: path.join(key.clone()) });
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            let common = if a.len() < b.len() { a.len() } else { b.len() };
            let mut i = 0;
            while i < common {
                diff_into(&a[i], &b[i], &path.join(i.to_string()), out);
                i += 1;
            }
            while i < b.len() {
                out.push(Operation::Add { path: path.join(i.to_string()), value: b[i].clone() });
                i += 1;
            }
            // Remove from the end, so the indices stay right.
            let mut j = a.len();
            while j > b.len() {
                j -= 1;
                out.push(Operation::Remove { path: path.join(j.to_string()) });
            }
        }
        _ => {
            if from != to {
                out.push(Operation::Replace { path: path.clone(), value: to.clone() });
            }
        }
    }
}

fn in_operation(e: Error, index: usize) -> Error {
    let detail = match e.detail() {
        Some(d) => format!("operation {index}: {d}"),
        None => format!("operation {index}"),
    };
    Error::new(e.code()).with_detail(detail)
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorCode::InvalidPatch).with_detail(message)
}

fn member_pointer(o: &Object, name: &str) -> Result<Pointer> {
    match o.get(name) {
        Some(Value::String(s)) => Pointer::parse(s.as_str()).map_err(|e| {
            let detail = e.detail().unwrap_or("bad pointer").to_string();
            invalid(format!("\"{name}\": {detail}").as_str())
        }),
        Some(_) => Err(invalid(format!("\"{name}\" must be a string").as_str())),
        None => Err(invalid(format!("missing \"{name}\"").as_str())),
    }
}

fn member_value(o: &Object) -> Result<Value> {
    match o.get("value") {
        Some(v) => Ok(v.clone()),
        None => Err(invalid("missing \"value\"")),
    }
}

fn read_operation(item: &Value) -> Result<Operation> {
    let o = match item {
        Value::Object(o) => o,
        _ => return Err(invalid("an operation must be an object")),
    };
    let op = match o.get("op") {
        Some(Value::String(s)) => s.as_str(),
        Some(_) => return Err(invalid("\"op\" must be a string")),
        None => return Err(invalid("missing \"op\"")),
    };
    match op {
        "add" => Ok(Operation::Add { path: member_pointer(o, "path")?, value: member_value(o)? }),
        "remove" => Ok(Operation::Remove { path: member_pointer(o, "path")? }),
        "replace" => Ok(Operation::Replace { path: member_pointer(o, "path")?, value: member_value(o)? }),
        "move" => Ok(Operation::Move { from: member_pointer(o, "from")?, path: member_pointer(o, "path")? }),
        "copy" => Ok(Operation::Copy { from: member_pointer(o, "from")?, path: member_pointer(o, "path")? }),
        "test" => Ok(Operation::Test { path: member_pointer(o, "path")?, value: member_value(o)? }),
        other => Err(invalid(format!("unknown op {other:?}").as_str())),
    }
}

fn failed(message: String) -> Error {
    Error::new(ErrorCode::PatchFailed).with_detail(message)
}

fn apply_one(doc: &mut Value, op: &Operation) -> Result<()> {
    match op {
        Operation::Add { path, value } => add(doc, path, value.clone()),
        Operation::Remove { path } => remove(doc, path).map(|_| ()),
        Operation::Replace { path, value } => match path.get_mut(doc) {
            Some(target) => {
                *target = value.clone();
                Ok(())
            }
            None => Err(failed(format!("{path:?} does not exist", path = path.to_string()))),
        },
        Operation::Move { from, path } => {
            if path.is_inside(from) {
                return Err(failed(format!("can't move {} into itself, to {}", from, path)));
            }
            if from == path {
                return match from.get(doc) {
                    Some(_) => Ok(()),
                    None => Err(failed(format!("{:?} does not exist", from.to_string()))),
                };
            }
            let value = remove(doc, from)?;
            add(doc, path, value)
        }
        Operation::Copy { from, path } => {
            let value = match from.get(doc) {
                Some(v) => v.clone(),
                None => return Err(failed(format!("{:?} does not exist", from.to_string()))),
            };
            add(doc, path, value)
        }
        Operation::Test { path, value } => match path.get(doc) {
            Some(actual) => {
                if actual == value {
                    Ok(())
                } else {
                    Err(Error::new(ErrorCode::TestFailed).with_detail(format!(
                        "{:?} is {}, not {}",
                        path.to_string(),
                        actual,
                        value
                    )))
                }
            }
            None => {
                Err(Error::new(ErrorCode::TestFailed).with_detail(format!("{:?} does not exist", path.to_string())))
            }
        },
    }
}

fn add(doc: &mut Value, path: &Pointer, value: Value) -> Result<()> {
    let (parent, last) = match path.split_last() {
        Some(parts) => parts,
        None => {
            *doc = value;
            return Ok(());
        }
    };
    let target = match parent.get_mut(doc) {
        Some(t) => t,
        None => return Err(failed(format!("the parent of {:?} does not exist", path.to_string()))),
    };
    match target {
        Value::Object(o) => {
            o.insert(last, value);
            Ok(())
        }
        Value::Array(items) => {
            if last == "-" {
                items.push(value);
                return Ok(());
            }
            match array_index(last) {
                Some(i) => {
                    if i > items.len() {
                        return Err(failed(format!("index {i} is past the end of an array of {}", items.len())));
                    }
                    items.insert(i, value);
                    Ok(())
                }
                None => Err(failed(format!("{last:?} is not an array index"))),
            }
        }
        other => Err(failed(format!("the parent of {:?} is a {}, not a container", path.to_string(), other.kind()))),
    }
}

fn remove(doc: &mut Value, path: &Pointer) -> Result<Value> {
    let (parent, last) = match path.split_last() {
        Some(parts) => parts,
        None => return Err(failed(String::from("can't remove the whole document"))),
    };
    let target = match parent.get_mut(doc) {
        Some(t) => t,
        None => return Err(failed(format!("{:?} does not exist", path.to_string()))),
    };
    match target {
        Value::Object(o) => match o.remove(last) {
            Some(v) => Ok(v),
            None => Err(failed(format!("{:?} does not exist", path.to_string()))),
        },
        Value::Array(items) => match array_index(last) {
            Some(i) => {
                if i < items.len() {
                    Ok(items.remove(i))
                } else {
                    Err(failed(format!("{:?} does not exist", path.to_string())))
                }
            }
            None => Err(failed(format!("{last:?} is not an array index"))),
        },
        _ => Err(failed(format!("{:?} does not exist", path.to_string()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn run(doc: &str, patch: &str) -> Result<String> {
        let mut d = parse(doc).unwrap();
        Patch::parse(patch)?.apply(&mut d)?;
        Ok(d.to_string())
    }

    #[test]
    fn operations() {
        assert_eq!(run(r#"{"a":1}"#, r#"[{"op":"add","path":"/b","value":2}]"#).unwrap(), r#"{"a":1,"b":2}"#);
        assert_eq!(run(r#"[1,3]"#, r#"[{"op":"add","path":"/1","value":2}]"#).unwrap(), "[1,2,3]");
        assert_eq!(run(r#"[1]"#, r#"[{"op":"add","path":"/-","value":2}]"#).unwrap(), "[1,2]");
        assert_eq!(run(r#"{"a":1,"b":2}"#, r#"[{"op":"remove","path":"/a"}]"#).unwrap(), r#"{"b":2}"#);
        assert_eq!(run(r#"{"a":1}"#, r#"[{"op":"replace","path":"/a","value":[]}]"#).unwrap(), r#"{"a":[]}"#);
        assert_eq!(
            run(r#"{"a":{"b":1},"c":[]}"#, r#"[{"op":"move","from":"/a/b","path":"/c/0"}]"#).unwrap(),
            r#"{"a":{},"c":[1]}"#
        );
        assert_eq!(run(r#"{"a":[1]}"#, r#"[{"op":"copy","from":"/a","path":"/b"}]"#).unwrap(), r#"{"a":[1],"b":[1]}"#);
        assert_eq!(run(r#"{"a":1.0}"#, r#"[{"op":"test","path":"/a","value":1}]"#).unwrap(), r#"{"a":1.0}"#);
        assert_eq!(run(r#"{"a":1}"#, r#"[{"op":"replace","path":"","value":true}]"#).unwrap(), "true");
    }

    #[test]
    fn failures_change_nothing() {
        let mut doc = parse(r#"{"a":1}"#).unwrap();
        let patch =
            Patch::parse(r#"[{"op":"add","path":"/b","value":2},{"op":"test","path":"/a","value":2}]"#).unwrap();
        let e = patch.apply(&mut doc).unwrap_err();
        assert_eq!(e.code(), ErrorCode::TestFailed);
        assert!(e.detail().unwrap().starts_with("operation 1"));
        assert_eq!(doc.to_string(), r#"{"a":1}"#);
    }

    #[test]
    fn errors() {
        let cases: [(&str, &str, ErrorCode); 9] = [
            ("{}", r#"{"op":"add"}"#, ErrorCode::InvalidPatch),
            ("{}", r#"[{"op":"frob","path":"/a"}]"#, ErrorCode::InvalidPatch),
            ("{}", r#"[{"op":"add","path":"/a"}]"#, ErrorCode::InvalidPatch),
            ("{}", r#"[{"op":"add","path":"a","value":1}]"#, ErrorCode::InvalidPatch),
            ("{}", r#"[{"op":"remove","path":"/a"}]"#, ErrorCode::PatchFailed),
            ("[1]", r#"[{"op":"add","path":"/3","value":1}]"#, ErrorCode::PatchFailed),
            ("[1]", r#"[{"op":"add","path":"/01","value":1}]"#, ErrorCode::PatchFailed),
            (r#"{"a":{}}"#, r#"[{"op":"move","from":"/a","path":"/a/b"}]"#, ErrorCode::PatchFailed),
            ("{}", r#"[{"op":"remove","path":""}]"#, ErrorCode::PatchFailed),
        ];
        for (doc, patch, code) in cases {
            assert_eq!(run(doc, patch).unwrap_err().code(), code, "{patch}");
        }
    }

    #[test]
    fn round_trips_as_json() {
        let text = r#"[{"op":"add","path":"/a~1b","value":1},{"op":"move","from":"/x","path":"/y"},{"op":"remove","path":"/z"}]"#;
        assert_eq!(Patch::parse(text).unwrap().to_value().to_string(), text);
    }
}
