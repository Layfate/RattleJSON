//! # RattleJSON
//!
//! A JSON library written in [Rattle](https://github.com/anthropics/rattle)'s
//! Rust dialect, with no dependencies.
//!
//! - **RFC 8259 parsing** that accepts exactly the JSON grammar, checked
//!   against the whole of JSONTestSuite.
//! - **Diagnostics** with a code, a line and column, a hint and a code frame.
//! - **Lossless numbers**: a [`Number`] keeps the digits it was written with,
//!   so big integers and long decimals survive a round trip.
//! - **Streaming**: [`Reader`] pulls [`Event`]s from any [`std::io::Read`]
//!   in constant memory, and can hand out whole values one at a time.
//! - **Resource limits** on depth, string, number and input size
//!   ([`Limits`]), on by default.
//! - **JSON Pointer** (RFC 6901), **JSON Patch** (RFC 6902) and
//!   **canonical JSON** (RFC 8785).
//! - **Repair** of broken JSON, opt-in, with a record of every change.
//!
//! ```
//! use rattlejson::{parse, to_string, Value};
//!
//! let value = parse(r#"{"id": 12345678901234567890, "tags": ["a", "b"]}"#).unwrap();
//! assert_eq!(value.pointer("/tags/1").and_then(Value::as_str), Some("b"));
//! // The big integer keeps every digit.
//! assert_eq!(to_string(&value), r#"{"id":12345678901234567890,"tags":["a","b"]}"#);
//!
//! let error = parse("[1, 2,]").unwrap_err();
//! assert_eq!(error.code().name(), "trailing-comma");
//! assert_eq!(error.line(), 1);
//! assert_eq!(error.column(), 6);
//! ```
//!
//! ## Rattle
//!
//! The crate keeps to the rules of Rattle's Rust dialect, so the same files
//! build with stock Rust and with Rattle. A Rattle build proves the whole
//! crate free of undefined behaviour; see `VERIFICATION.md` for what is
//! proved, what is tested, and what is assumed.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
// The dialect has no auto-deref from `&&str` and no `String` to `str` deref,
// so some explicit forms that clippy would shorten are required there.
#![allow(clippy::explicit_auto_deref)]
#![allow(clippy::collapsible_if)]
#![allow(clippy::collapsible_else_if)]
// Rattle proves plain `match`es and counted loops more easily than closures
// and iterator adapters, so the code keeps the explicit forms that these
// lints would shorten.
#![allow(clippy::manual_map)]
#![allow(clippy::question_mark)]
#![allow(clippy::manual_unwrap_or)]
#![allow(clippy::manual_unwrap_or_default)]
#![allow(clippy::explicit_counter_loop)]
#![allow(clippy::manual_range_contains)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::match_like_matches_macro)]

pub mod canonical;
mod error;
// The proved kernels: with Rattle the crate in kernel/, and with stock Rust
// its twin without the contracts (kernel/twin keeps them equal).
#[cfg(not(feature = "rattle"))]
mod kernel;
mod number;
mod object;
mod options;
pub mod patch;
pub mod pointer;
mod reader;
pub mod repair;
mod tree;
mod unicode;
mod value;
mod write;

#[cfg(feature = "rattle")]
use rattlejson_kernel as kernel;

pub use error::{Error, ErrorCode, Position, frame, locate};
pub use number::Number;
pub use object::Object;
pub use options::{DuplicateKeys, Limits, LoneSurrogates, Options};
pub use pointer::Pointer;
pub use reader::{Event, Reader};
pub use value::Value;
pub use write::{WriteOptions, to_string, to_string_pretty, to_string_with};

/// The crate's result type.
pub type Result<T> = std::result::Result<T, Error>;

/// Parses a JSON text with the default [`Options`].
///
/// Duplicate keys are allowed and the last one wins, as in most JSON
/// libraries; use [`Options::strict`] to reject them.
pub fn parse(text: &str) -> Result<Value> {
    tree::parse_slice(text.as_bytes(), &Options::default())
}

/// Parses JSON from bytes, which must be UTF-8. A byte order mark at the
/// start is skipped.
pub fn parse_bytes(bytes: &[u8]) -> Result<Value> {
    tree::parse_slice(bytes, &Options::default())
}

/// Parses JSON from bytes with the given options.
pub fn parse_with(bytes: &[u8], options: &Options) -> Result<Value> {
    tree::parse_slice(bytes, options)
}

/// Parses one JSON value from a reader, reading only as much as it needs at
/// a time. For a stream of many values, use [`Reader`] directly.
pub fn parse_reader<R: std::io::Read>(input: R, options: &Options) -> Result<Value> {
    let mut reader = Reader::with_options(input, options.clone());
    let value = reader.next_value()?;
    match value {
        Some(value) => {
            reader.finish()?;
            Ok(value)
        }
        None => Err(Error::at(ErrorCode::EmptyInput, Reader::position(&reader))),
    }
}

/// Checks that bytes are one valid JSON text, in constant memory apart from
/// the open containers (and their keys, under [`DuplicateKeys::Error`]).
pub fn validate(bytes: &[u8], options: &Options) -> Result<()> {
    let mut reader = Reader::with_options(bytes, options.clone());
    loop {
        let event = reader.next_event()?;
        if event.is_none() {
            return Ok(());
        }
    }
}

/// The crate's version, as in `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
