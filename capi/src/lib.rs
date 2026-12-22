//! The C interface of RattleJSON. `include/rattlejson.h` documents it for its
//! callers; the comments here say why each `unsafe` step is sound if they
//! keep to it.
//!
//! Every call that can fail returns a [`Outcome`] behind a pointer, which the
//! caller frees with `rattlejson_free`. Texts and values borrow from it.

// The exported functions share one safety contract, stated above the first.
#![allow(clippy::missing_safety_doc)]

use std::ptr;

use rattlejson::canonical::canonicalize;
use rattlejson::patch::{Patch, diff};
use rattlejson::repair::repair_bytes;
use rattlejson::{
    DuplicateKeys, Error, ErrorCode, Event, LoneSurrogates, Number, Object, Options, Pointer, Reader, Value,
    WriteOptions, parse_with, to_string, to_string_with,
};

mod events;

/// Refuse repeated keys.
const STRICT: u32 = 1;
/// `STRICT`, with tight limits.
const UNTRUSTED: u32 = 2;
/// Read half a surrogate pair as U+FFFD.
const REPLACE_SURROGATES: u32 = 4;
/// Write with two spaces of indentation.
const PRETTY: u32 = 16;
/// Write members in key order.
const SORT_KEYS: u32 = 32;
/// Write only ASCII.
const ASCII: u32 = 64;

fn parse_options(flags: u32) -> Options {
    let mut options = if flags & UNTRUSTED != 0 {
        Options::untrusted()
    } else if flags & STRICT != 0 {
        Options::default().with_duplicate_keys(DuplicateKeys::Error)
    } else {
        Options::default()
    };
    if flags & REPLACE_SURROGATES != 0 {
        options = options.with_lone_surrogates(LoneSurrogates::Replace);
    }
    options
}

fn write_options(flags: u32) -> WriteOptions {
    let mut options = if flags & PRETTY != 0 { WriteOptions::pretty(2) } else { WriteOptions::compact() };
    options.sort_keys = flags & SORT_KEYS != 0;
    options.ascii_only = flags & ASCII != 0;
    options
}

/// An error, with its texts made up front so that C can borrow them.
struct Failure {
    error: Error,
    message: String,
}

/// What a call gave: an error, or a document, a text or both.
pub struct Outcome {
    failure: Option<Failure>,
    root: Value,
    output: Vec<u8>,
    /// Repair's changes, as JSON.
    fixes: String,
}

impl Outcome {
    fn text(text: String) -> Outcome {
        Outcome::bytes(text.into_bytes())
    }

    fn bytes(output: Vec<u8>) -> Outcome {
        Outcome { failure: None, root: Value::Null, output, fixes: String::new() }
    }
}

type Made = Result<Outcome, Error>;

/// Hands a result to C, which gives it back to `rattlejson_free`.
fn give(made: Made) -> *mut Outcome {
    let outcome = match made {
        Ok(outcome) => outcome,
        Err(error) => {
            let message = error.message();
            let mut outcome = Outcome::bytes(Vec::new());
            outcome.failure = Some(Failure { error, message });
            outcome
        }
    };
    Box::into_raw(Box::new(outcome))
}

/// The bytes that C passed. Null stands for no bytes, whatever the length.
///
/// # Safety
///
/// Unless it is null, `data` points to `len` bytes that stay unchanged for `'a`.
unsafe fn bytes<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if data.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(data, len) } }
}

/// Gives C a text that `text`'s owner keeps: its address, and its length
/// through `len` unless that is null.
///
/// # Safety
///
/// `len` is null or may be written to.
unsafe fn lend(text: &[u8], len: *mut usize) -> *const u8 {
    if !len.is_null() {
        unsafe { *len = text.len() };
    }
    text.as_ptr()
}

/// The same for a text that may be missing, which is null.
///
/// # Safety
///
/// As for `lend`.
unsafe fn lend_or_null(text: Option<&[u8]>, len: *mut usize) -> *const u8 {
    match text {
        Some(text) => unsafe { lend(text, len) },
        None => {
            if !len.is_null() {
                unsafe { *len = 0 };
            }
            ptr::null()
        }
    }
}

fn utf8(bytes: &[u8]) -> Result<&str, Error> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(_) => Err(Error::new(ErrorCode::InvalidUtf8)),
    }
}

// Each exported function below asks of its caller what include/rattlejson.h
// says: a pointer to text comes with its length, a value or a result came from
// this library, and its result wasn't freed. Null is always allowed.

/// The library's version, such as `0.1.0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_version(len: *mut usize) -> *const u8 {
    unsafe { lend(rattlejson::VERSION.as_bytes(), len) }
}

/// Frees a result, with every text and value that came from it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_free(result: *mut Outcome) {
    if !result.is_null() {
        drop(unsafe { Box::from_raw(result) });
    }
}

// ----- operations on whole texts -----

/// Parses a document, whose value is `rattlejson_root`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_parse(json: *const u8, len: usize, flags: u32) -> *mut Outcome {
    let json = unsafe { bytes(json, len) };
    give(parse(json, flags))
}

fn parse(json: &[u8], flags: u32) -> Made {
    let mut outcome = Outcome::bytes(Vec::new());
    outcome.root = parse_with(json, &parse_options(flags))?;
    Ok(outcome)
}

/// Writes a document again, as `PRETTY`, `SORT_KEYS` and `ASCII` say.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_format(json: *const u8, len: usize, flags: u32) -> *mut Outcome {
    let json = unsafe { bytes(json, len) };
    give(format(json, flags))
}

fn format(json: &[u8], flags: u32) -> Made {
    let value = parse_with(json, &parse_options(flags))?;
    Ok(Outcome::text(to_string_with(&value, &write_options(flags))))
}

/// Writes a document as RFC 8785's canonical JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_canonicalize(json: *const u8, len: usize) -> *mut Outcome {
    let json = unsafe { bytes(json, len) };
    give(canonicalize(json).map(Outcome::text))
}

/// Repairs broken JSON. `rattlejson_fixes` lists what changed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_repair(json: *const u8, len: usize, flags: u32) -> *mut Outcome {
    let json = unsafe { bytes(json, len) };
    give(repair(json, flags))
}

fn repair(json: &[u8], flags: u32) -> Made {
    let repaired = repair_bytes(json, &parse_options(flags).limits)?;
    let mut fixes = Vec::new();
    for fix in &repaired.fixes {
        let mut entry = Object::new();
        entry.insert("kind", fix.kind.name());
        entry.insert("description", fix.description());
        entry.insert("offset", fix.position.offset as u64);
        entry.insert("line", fix.position.line as u64);
        entry.insert("column", fix.position.column as u64);
        fixes.push(Value::Object(entry));
    }
    let mut outcome = Outcome::text(repaired.text);
    outcome.fixes = to_string(&Value::Array(fixes));
    Ok(outcome)
}

/// Applies an RFC 6902 patch and writes the document that it gives.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_patch(
    json: *const u8,
    len: usize,
    patch: *const u8,
    patch_len: usize,
    flags: u32,
) -> *mut Outcome {
    let (json, patch) = unsafe { (bytes(json, len), bytes(patch, patch_len)) };
    give(patched(json, patch, flags))
}

fn patched(json: &[u8], patch: &[u8], flags: u32) -> Made {
    let options = parse_options(flags);
    let mut value = parse_with(json, &options)?;
    Patch::from_value(&parse_with(patch, &options)?)?.apply(&mut value)?;
    Ok(Outcome::text(to_string_with(&value, &write_options(flags))))
}

/// Writes the RFC 6902 patch that turns `from` into `to`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_diff(
    from: *const u8,
    from_len: usize,
    to: *const u8,
    to_len: usize,
    flags: u32,
) -> *mut Outcome {
    let (from, to) = unsafe { (bytes(from, from_len), bytes(to, to_len)) };
    give(difference(from, to, flags))
}

fn difference(from: &[u8], to: &[u8], flags: u32) -> Made {
    let options = parse_options(flags);
    let patch = diff(&parse_with(from, &options)?, &parse_with(to, &options)?);
    Ok(Outcome::text(to_string_with(&patch.to_value(), &write_options(flags))))
}

/// Parses a document into the event encoding of `events.rs`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_to_events(json: *const u8, len: usize, flags: u32) -> *mut Outcome {
    let json = unsafe { bytes(json, len) };
    give(events::encode(json, &parse_options(flags)).map(Outcome::bytes))
}

/// Writes the document that events in the encoding of `events.rs` describe.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_from_events(data: *const u8, len: usize, flags: u32) -> *mut Outcome {
    let data = unsafe { bytes(data, len) };
    give(events::decode(data).map(|value| Outcome::text(to_string_with(&value, &write_options(flags)))))
}

// ----- results -----

/// Whether the call succeeded. False for null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_ok(result: *const Outcome) -> bool {
    match unsafe { result.as_ref() } {
        Some(outcome) => outcome.failure.is_none(),
        None => false,
    }
}

/// The text that the call wrote. Null after an error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_output(result: *const Outcome, len: *mut usize) -> *const u8 {
    let text = match unsafe { result.as_ref() } {
        Some(outcome) if outcome.failure.is_none() => Some(outcome.output.as_slice()),
        _ => None,
    };
    unsafe { lend_or_null(text, len) }
}

/// Repair's changes, as a JSON array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_fixes(result: *const Outcome, len: *mut usize) -> *const u8 {
    let text = match unsafe { result.as_ref() } {
        Some(outcome) if !outcome.fixes.is_empty() => Some(outcome.fixes.as_bytes()),
        _ => None,
    };
    unsafe { lend_or_null(text, len) }
}

/// # Safety
///
/// `result` is null or a live result.
unsafe fn failure<'a>(result: *const Outcome) -> Option<&'a Failure> {
    match unsafe { result.as_ref() } {
        Some(outcome) => outcome.failure.as_ref(),
        None => None,
    }
}

/// The error's stable name, such as `trailing-comma`. Null if there is none.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_error_code(result: *const Outcome, len: *mut usize) -> *const u8 {
    let text = unsafe { failure(result) }.map(|f| f.error.code().name().as_bytes());
    unsafe { lend_or_null(text, len) }
}

/// What went wrong, in a sentence. Null if nothing did.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_error_message(result: *const Outcome, len: *mut usize) -> *const u8 {
    let text = unsafe { failure(result) }.map(|f| f.message.as_bytes());
    unsafe { lend_or_null(text, len) }
}

/// How to mend it. Null if there is no hint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_error_hint(result: *const Outcome, len: *mut usize) -> *const u8 {
    let text = unsafe { failure(result) }.and_then(|f| f.error.hint()).map(str::as_bytes);
    unsafe { lend_or_null(text, len) }
}

/// The error's place in bytes from the start of the input.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_error_offset(result: *const Outcome) -> usize {
    unsafe { failure(result) }.map_or(0, |f| f.error.offset())
}

/// The error's line, from 1, or 0 if it has no place.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_error_line(result: *const Outcome) -> usize {
    unsafe { failure(result) }.map_or(0, |f| f.error.line())
}

/// The error's column in characters, from 1, or 0 if it has no place.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_error_column(result: *const Outcome) -> usize {
    unsafe { failure(result) }.map_or(0, |f| f.error.column())
}

// ----- values -----

/// The parsed document's value. Null after an error.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_root(result: *const Outcome) -> *const Value {
    match unsafe { result.as_ref() } {
        Some(outcome) if outcome.failure.is_none() => &outcome.root,
        _ => ptr::null(),
    }
}

/// What kind of value it is, as in the header's `rattlejson_kind_t`. Null is
/// `RATTLEJSON_MISSING`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_kind(value: *const Value) -> u32 {
    match unsafe { value.as_ref() } {
        None => 0,
        Some(Value::Null) => 1,
        Some(Value::Bool(_)) => 2,
        Some(Value::Number(_)) => 3,
        Some(Value::String(_)) => 4,
        Some(Value::Array(_)) => 5,
        Some(Value::Object(_)) => 6,
    }
}

/// Whether the value is `true`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_is_true(value: *const Value) -> bool {
    matches!(unsafe { value.as_ref() }, Some(Value::Bool(true)))
}

/// A string's text, or a number's digits as written. Null for other kinds.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_text(value: *const Value, len: *mut usize) -> *const u8 {
    let text = match unsafe { value.as_ref() } {
        Some(Value::String(s)) => Some(s.as_bytes()),
        Some(Value::Number(n)) => Some(n.as_str().as_bytes()),
        _ => None,
    };
    unsafe { lend_or_null(text, len) }
}

/// Reads a whole number that fits an `int64_t`. False, writing nothing, for
/// any other value.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_int64(value: *const Value, out: *mut i64) -> bool {
    match unsafe { value.as_ref() }.and_then(Value::as_i64) {
        Some(n) if !out.is_null() => {
            unsafe { *out = n };
            true
        }
        _ => false,
    }
}

/// Reads a whole number that fits a `uint64_t`, likewise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_uint64(value: *const Value, out: *mut u64) -> bool {
    match unsafe { value.as_ref() }.and_then(Value::as_u64) {
        Some(n) if !out.is_null() => {
            unsafe { *out = n };
            true
        }
        _ => false,
    }
}

/// Reads the double nearest to a number, which may have lost digits.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_double(value: *const Value, out: *mut f64) -> bool {
    match unsafe { value.as_ref() }.and_then(Value::as_f64) {
        Some(n) if !out.is_null() => {
            unsafe { *out = n };
            true
        }
        _ => false,
    }
}

/// How many elements or members it has. 0 for a scalar.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_length(value: *const Value) -> usize {
    match unsafe { value.as_ref() } {
        Some(Value::Array(items)) => items.len(),
        Some(Value::Object(object)) => object.len(),
        _ => 0,
    }
}

/// An element, or a member's value, by its place. Null past the end.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_at(value: *const Value, index: usize) -> *const Value {
    match unsafe { value.as_ref() } {
        Some(Value::Array(items)) => address(items.get(index)),
        Some(Value::Object(object)) => address(object.as_slice().get(index).map(|member| &member.1)),
        _ => ptr::null(),
    }
}

/// A member's key by its place. Null past the end.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_key(value: *const Value, index: usize, len: *mut usize) -> *const u8 {
    let key = match unsafe { value.as_ref() } {
        Some(Value::Object(object)) => object.as_slice().get(index).map(|member| member.0.as_bytes()),
        _ => None,
    };
    unsafe { lend_or_null(key, len) }
}

/// A member's value by its key. Null if there is none.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_get(value: *const Value, key: *const u8, len: usize) -> *const Value {
    let key = unsafe { bytes(key, len) };
    match (unsafe { value.as_ref() }, utf8(key)) {
        (Some(value), Ok(key)) => address(value.get(key)),
        _ => ptr::null(),
    }
}

/// The value that an RFC 6901 pointer names. Null if there is none.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_pointer(value: *const Value, pointer: *const u8, len: usize) -> *const Value {
    let pointer = unsafe { bytes(pointer, len) };
    match (unsafe { value.as_ref() }, utf8(pointer).and_then(Pointer::parse)) {
        (Some(value), Ok(pointer)) => address(pointer.get(value)),
        _ => ptr::null(),
    }
}

fn address(value: Option<&Value>) -> *const Value {
    match value {
        Some(value) => value,
        None => ptr::null(),
    }
}

// ----- WebAssembly -----

/// Room for a text that the host passes in. WebAssembly's host has no
/// allocator of its own.
#[cfg(target_family = "wasm")]
#[unsafe(no_mangle)]
pub extern "C" fn rattlejson_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()).cast::<u8>()
}

/// Frees room of `len` bytes that `rattlejson_alloc(len)` gave.
#[cfg(target_family = "wasm")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rattlejson_dealloc(data: *mut u8, len: usize) {
    if !data.is_null() {
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(data, len)) });
    }
}
