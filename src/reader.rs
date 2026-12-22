//! The streaming parser.
//!
//! [`Reader`] is a pull parser: each call to [`Reader::next_event`] reads just
//! enough input for one [`Event`]. It is a state machine with an explicit
//! stack, so no input, however deeply nested, can overflow the call stack,
//! and it holds only one buffer of input at a time. Every other parser in
//! the crate is built on it.

use std::collections::HashSet;
use std::io::Read;

use crate::error::{Error, ErrorCode, Position};
use crate::options::{DuplicateKeys, LoneSurrogates, Options};
use crate::unicode;
use crate::{Number, Result, Value};

/// The bytes that end a run of plain string characters: `"`, `\\`, the
/// control characters, and every non-ASCII byte (which is checked apart).
const STOPS_STRING_RUN: [bool; 256] = {
    let mut table = [false; 256];
    let mut b = 0;
    while b < 256 {
        table[b] = b < 0x20 || b >= 0x80 || b == b'"' as usize || b == b'\\' as usize;
        b += 1;
    }
    table
};

/// How many bytes are read from the input at a time.
const CHUNK: usize = 64 * 1024;

/// One step through a JSON document.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `{`
    BeginObject,
    /// `}`
    EndObject,
    /// `[`
    BeginArray,
    /// `]`
    EndArray,
    /// An object member's key. Its value's events follow.
    Key(String),
    /// A string value.
    String(String),
    /// A number value, with every digit.
    Number(Number),
    /// `true` or `false`.
    Bool(bool),
    /// `null`.
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Before the first value, or between values of a stream.
    Start,
    /// A value must come next.
    Value,
    /// Just after `[`.
    ArrayFirst,
    /// Just after `{`.
    ObjectFirst,
    /// A key must come next.
    Key,
    /// Just after a value.
    After,
    /// Finished.
    End,
}

struct Frame {
    array: bool,
    /// The keys seen so far, when repeated keys are refused.
    keys: Option<HashSet<String>>,
}

/// A pull parser over any [`std::io::Read`].
///
/// ```
/// use rattlejson::{Event, Reader};
///
/// let mut reader = Reader::new(r#"{"a": [1, true]}"#.as_bytes());
/// let mut events = Vec::new();
/// while let Some(event) = reader.next_event().unwrap() {
///     events.push(event);
/// }
/// assert_eq!(events[1], Event::Key("a".into()));
/// assert_eq!(events.len(), 7);
/// ```
///
/// To walk a large array one element at a time, read its `BeginArray` and
/// then call [`next_value`](Reader::next_value) until it returns `None`:
///
/// ```
/// use rattlejson::{Event, Reader};
///
/// let mut reader = Reader::new(r#"[{"id": 1}, {"id": 2}]"#.as_bytes());
/// assert_eq!(reader.next_event().unwrap(), Some(Event::BeginArray));
/// let mut ids = Vec::new();
/// while let Some(item) = reader.next_value().unwrap() {
///     ids.push(item.get("id").and_then(|v| v.as_i64()).unwrap());
/// }
/// assert_eq!(ids, [1, 2]);
/// ```
///
/// After an error, every later call returns the same error.
pub struct Reader<R> {
    input: R,
    buf: Vec<u8>,
    /// The next byte to read in `buf`.
    pos: usize,
    /// How much of `buf` holds input.
    end: usize,
    /// The offset in the input of `buf[0]`.
    base: usize,
    eof: bool,
    /// Input past `max_input_bytes` was seen.
    over_limit: bool,
    line: usize,
    column: usize,
    stack: Vec<Frame>,
    state: State,
    options: Options,
    scratch: Vec<u8>,
    error: Option<Error>,
    event_start: Position,
    string_start: Position,
    /// Top-level values read so far.
    values: usize,
}

impl<R: Read> Reader<R> {
    /// A reader with the default [`Options`].
    pub fn new(input: R) -> Reader<R> {
        Reader::with_options(input, Options::default())
    }

    /// A reader with the given options.
    pub fn with_options(input: R, options: Options) -> Reader<R> {
        Reader {
            input,
            buf: Vec::new(),
            pos: 0,
            end: 0,
            base: 0,
            eof: false,
            over_limit: false,
            line: 1,
            column: 1,
            stack: Vec::new(),
            state: State::Start,
            options,
            scratch: Vec::new(),
            error: None,
            event_start: Position::START,
            string_start: Position::START,
            values: 0,
        }
    }

    /// Where the reader is in the input: the next byte it will read.
    pub fn position(&self) -> Position {
        self.here()
    }

    /// The same as `position`, which `Iterator::position` hides inside
    /// methods that take `&mut self`.
    fn here(&self) -> Position {
        Position { offset: self.base.saturating_add(self.pos), line: self.line, column: self.column }
    }

    /// Where the last event started.
    pub fn event_position(&self) -> Position {
        self.event_start
    }

    /// How many arrays and objects are open.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The options it reads with.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// The next event, or `None` at the end of the input.
    pub fn next_event(&mut self) -> Result<Option<Event>> {
        if let Some(e) = &self.error {
            return Err(e.clone());
        }
        match self.step() {
            Ok(event) => Ok(event),
            Err(e) => {
                self.error = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Reads the next whole value: a scalar, or an array or object with
    /// everything in it. Returns `None` at the end of the input or of the
    /// enclosing array or object, whose closing event it consumes.
    ///
    /// Inside an object, read each key with [`next_event`](Reader::next_event)
    /// first; meeting a key here is an error.
    pub fn next_value(&mut self) -> Result<Option<Value>> {
        let first = match self.next_event()? {
            Some(e) => e,
            None => return Ok(None),
        };
        match first {
            Event::EndArray | Event::EndObject => Ok(None),
            Event::Key(_) => Err(Error::at(ErrorCode::ExpectedValue, self.event_start)
                .with_detail("next_value met an object key; read keys with next_event")),
            other => {
                let rule = self.options.duplicate_keys;
                crate::tree::build(self, other, rule).map(Some)
            }
        }
    }

    /// Skips the next whole value, without building it. Returns `false` at
    /// the end of the input or of the enclosing array or object.
    pub fn skip_value(&mut self) -> Result<bool> {
        let mut depth: usize = 0;
        loop {
            let event = match self.next_event()? {
                Some(e) => e,
                None => return Ok(false),
            };
            match event {
                Event::BeginArray | Event::BeginObject => depth += 1,
                Event::EndArray | Event::EndObject => {
                    if depth == 0 {
                        return Ok(false);
                    }
                    depth -= 1;
                    if depth == 0 {
                        return Ok(true);
                    }
                }
                Event::Key(_) => {}
                _ => {
                    if depth == 0 {
                        return Ok(true);
                    }
                }
            }
        }
    }

    /// Checks that nothing but whitespace follows the value just read. Use it
    /// after [`next_value`](Reader::next_value) when reading exactly one value.
    pub fn finish(&mut self) -> Result<()> {
        match self.next_event()? {
            None => Ok(()),
            Some(_) => Err(Error::at(ErrorCode::TrailingContent, self.event_start)),
        }
    }

    // ----- input -----

    /// Makes sure that `buf[pos]` holds input, reading more if needed.
    /// Returns `false` at the end of the input.
    fn fill(&mut self) -> Result<bool> {
        if self.pos < self.end {
            return Ok(true);
        }
        if self.over_limit {
            return Err(Error::at(ErrorCode::InputLimit, self.here()));
        }
        if self.eof {
            return Ok(false);
        }
        // Everything before `pos` has been used, so the buffer starts over.
        self.base = self.base.saturating_add(self.pos);
        self.pos = 0;
        self.end = 0;
        if self.buf.len() < CHUNK {
            self.buf.resize(CHUNK, 0);
        }
        loop {
            match self.input.read(self.buf.as_mut_slice()) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(false);
                }
                Ok(n) => {
                    let allowed = self.options.limits.max_input_bytes.saturating_sub(self.base);
                    if n > allowed {
                        self.over_limit = true;
                        self.end = allowed;
                        if allowed == 0 {
                            return Err(Error::at(ErrorCode::InputLimit, self.here()));
                        }
                    } else {
                        self.end = n;
                    }
                    return Ok(true);
                }
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    return Err(Error::at(ErrorCode::Io, self.here()).with_detail(e.to_string()));
                }
            }
        }
    }

    fn peek(&mut self) -> Result<Option<u8>> {
        if self.pos < self.end {
            return Ok(Some(self.buf[self.pos]));
        }
        if self.fill()? { Ok(Some(self.buf[self.pos])) } else { Ok(None) }
    }

    /// Moves past one ASCII byte that isn't a newline.
    fn bump(&mut self) {
        self.pos += 1;
        self.column = self.column.saturating_add(1);
    }

    /// Skips whitespace and returns the byte after it, without consuming it.
    fn skip_whitespace(&mut self) -> Result<Option<u8>> {
        loop {
            while self.pos < self.end {
                let b = self.buf[self.pos];
                if b == b' ' || b == b'\t' || b == b'\r' {
                    self.bump();
                } else if b == b'\n' {
                    self.pos += 1;
                    self.line = self.line.saturating_add(1);
                    self.column = 1;
                } else {
                    return Ok(Some(b));
                }
            }
            if !self.fill()? {
                return Ok(None);
            }
        }
    }

    /// The character at the current position, for messages. Best effort: a
    /// character split across two reads shows as U+FFFD.
    fn current_char(&self) -> Option<char> {
        if self.pos >= self.end {
            return None;
        }
        let b = self.buf[self.pos];
        if b < 0x80 {
            return Some(char::from(b));
        }
        let rest = &self.buf[self.pos..self.end];
        match unicode::check_sequence(rest) {
            Ok(length) => match std::str::from_utf8(&rest[..length]) {
                Ok(s) => s.chars().next(),
                Err(_) => Some(char::REPLACEMENT_CHARACTER),
            },
            Err(_) => Some(char::REPLACEMENT_CHARACTER),
        }
    }

    fn unexpected(&self, code: ErrorCode) -> Error {
        Error::at(code, self.here()).with_found(self.current_char())
    }

    // ----- grammar -----

    fn step(&mut self) -> Result<Option<Event>> {
        loop {
            match self.state {
                State::Start => {
                    if self.values == 0 && self.base == 0 && self.pos == 0 {
                        self.skip_bom()?;
                    }
                    match self.skip_whitespace()? {
                        Some(_) => self.state = State::Value,
                        None => {
                            if self.values > 0 || self.options.multiple_values {
                                self.state = State::End;
                                return Ok(None);
                            }
                            return Err(Error::at(ErrorCode::EmptyInput, self.here()));
                        }
                    }
                }
                State::Value => return self.value().map(Some),
                State::ArrayFirst => {
                    if self.skip_whitespace()? == Some(b']') {
                        return Ok(Some(self.close()));
                    }
                    self.state = State::Value;
                }
                State::ObjectFirst => {
                    if self.skip_whitespace()? == Some(b'}') {
                        return Ok(Some(self.close()));
                    }
                    self.state = State::Key;
                }
                State::Key => return self.key().map(Some),
                State::After => {
                    let next = self.skip_whitespace()?;
                    let array = match self.stack.last() {
                        Some(frame) => frame.array,
                        None => {
                            // A top-level value is complete.
                            match next {
                                None => {
                                    self.state = State::End;
                                    return Ok(None);
                                }
                                Some(_) => {
                                    if self.options.multiple_values {
                                        self.state = State::Value;
                                        continue;
                                    }
                                    return Err(self.unexpected(ErrorCode::TrailingContent));
                                }
                            }
                        }
                    };
                    let (close, wrong) = if array {
                        (b']', ErrorCode::ExpectedCommaOrBracket)
                    } else {
                        (b'}', ErrorCode::ExpectedCommaOrBrace)
                    };
                    match next {
                        None => return Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
                        Some(b',') => {
                            let comma = self.here();
                            self.bump();
                            if self.skip_whitespace()? == Some(close) {
                                return Err(Error::at(ErrorCode::TrailingComma, comma));
                            }
                            self.state = if array { State::Value } else { State::Key };
                        }
                        Some(b) => {
                            if b == close {
                                return Ok(Some(self.close()));
                            }
                            return Err(self.unexpected(wrong));
                        }
                    }
                }
                State::End => return Ok(None),
            }
        }
    }

    /// Skips a UTF-8 byte order mark at the very start, as RFC 8259 allows.
    /// It may arrive split across reads, so it is read a byte at a time.
    fn skip_bom(&mut self) -> Result<()> {
        if self.peek()? != Some(0xEF) {
            return Ok(());
        }
        let start = self.here();
        let found = self.current_char();
        self.pos += 1;
        for expected in [0xBBu8, 0xBF] {
            if self.peek()? != Some(expected) {
                // Not a mark: a lead byte where a value should start.
                return Err(Error::at(ErrorCode::ExpectedValue, start).with_found(found));
            }
            self.pos += 1;
        }
        Ok(())
    }

    /// Consumes `]` or `}` and pops its frame.
    fn close(&mut self) -> Event {
        self.event_start = self.here();
        self.bump();
        let array = match self.stack.pop() {
            Some(frame) => frame.array,
            None => true,
        };
        self.after_value();
        if array { Event::EndArray } else { Event::EndObject }
    }

    fn after_value(&mut self) {
        self.state = State::After;
        if self.stack.is_empty() {
            self.values = self.values.saturating_add(1);
        }
    }

    fn open(&mut self, array: bool) -> Result<()> {
        if self.stack.len() >= self.options.limits.max_depth {
            return Err(Error::at(ErrorCode::DepthLimit, self.here()));
        }
        let keys =
            if !array && self.options.duplicate_keys == DuplicateKeys::Error { Some(HashSet::new()) } else { None };
        self.stack.push(Frame { array, keys });
        self.bump();
        Ok(())
    }

    fn value(&mut self) -> Result<Event> {
        let b = match self.skip_whitespace()? {
            Some(b) => b,
            None => return Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
        };
        self.event_start = self.here();
        match b {
            b'{' => {
                self.open(false)?;
                self.state = State::ObjectFirst;
                Ok(Event::BeginObject)
            }
            b'[' => {
                self.open(true)?;
                self.state = State::ArrayFirst;
                Ok(Event::BeginArray)
            }
            b'"' => {
                let s = self.string()?;
                self.after_value();
                Ok(Event::String(s))
            }
            b'-' | b'0'..=b'9' => {
                let n = self.number()?;
                self.after_value();
                Ok(Event::Number(n))
            }
            b't' => {
                self.literal(b"true")?;
                self.after_value();
                Ok(Event::Bool(true))
            }
            b'f' => {
                self.literal(b"false")?;
                self.after_value();
                Ok(Event::Bool(false))
            }
            b'n' => {
                self.literal(b"null")?;
                self.after_value();
                Ok(Event::Null)
            }
            _ => {
                let e = self.unexpected(ErrorCode::ExpectedValue);
                Err(match self.current_char() {
                    Some('\'') => e.with_detail("strings must be in double quotes"),
                    Some(c) => {
                        if c.is_alphabetic() {
                            e.with_detail(
                                "the literals are true, false and null, in lower case; strings need double quotes",
                            )
                        } else if c == '+' || c == '.' {
                            e.with_detail("a number starts with a digit or '-'")
                        } else {
                            e
                        }
                    }
                    None => e,
                })
            }
        }
    }

    fn key(&mut self) -> Result<Event> {
        let b = match self.skip_whitespace()? {
            Some(b) => b,
            None => return Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
        };
        self.event_start = self.here();
        if b != b'"' {
            return Err(self.unexpected(ErrorCode::ExpectedKey));
        }
        let key = self.string()?;
        let start = self.event_start;
        if let Some(frame) = self.stack.last_mut() {
            if let Some(keys) = &mut frame.keys {
                if keys.contains(key.as_str()) {
                    return Err(Error::at(ErrorCode::DuplicateKey, start).with_detail(format!("{key:?}")));
                }
                keys.insert(key.clone());
            }
        }
        match self.skip_whitespace()? {
            Some(b':') => self.bump(),
            Some(_) => return Err(self.unexpected(ErrorCode::ExpectedColon)),
            None => return Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
        }
        self.state = State::Value;
        Ok(Event::Key(key))
    }

    fn literal(&mut self, word: &[u8]) -> Result<()> {
        let start = self.here();
        let mut i = 0;
        while i < word.len() {
            match self.peek()? {
                Some(b) => {
                    if b != word[i] {
                        return Err(Error::at(ErrorCode::InvalidLiteral, start).with_found(self.current_char()));
                    }
                    self.bump();
                }
                None => return Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
            }
            i += 1;
        }
        Ok(())
    }

    fn number(&mut self) -> Result<Number> {
        if let Some(n) = self.number_in_buffer() {
            return Ok(n);
        }
        let start = self.here();
        let mut text = String::new();
        if self.peek()? == Some(b'-') {
            self.take_number_byte(&mut text, start)?;
        }
        match self.peek()? {
            Some(b'0') => {
                self.take_number_byte(&mut text, start)?;
                if let Some(b) = self.peek()? {
                    if b.is_ascii_digit() {
                        return Err(self
                            .unexpected(ErrorCode::InvalidNumber)
                            .with_detail("leading zeros are not allowed"));
                    }
                }
            }
            Some(b) => {
                if !b.is_ascii_digit() {
                    return Err(self.unexpected(ErrorCode::InvalidNumber));
                }
                self.take_digits(&mut text, start)?;
            }
            None => return Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
        }
        if self.peek()? == Some(b'.') {
            self.take_number_byte(&mut text, start)?;
            self.require_digit()?;
            self.take_digits(&mut text, start)?;
        }
        if let Some(b) = self.peek()? {
            if b == b'e' || b == b'E' {
                self.take_number_byte(&mut text, start)?;
                if let Some(sign) = self.peek()? {
                    if sign == b'+' || sign == b'-' {
                        self.take_number_byte(&mut text, start)?;
                    }
                }
                self.require_digit()?;
                self.take_digits(&mut text, start)?;
            }
        }
        // The code above finds the place of an error. The proved check
        // decides, on this path as on the fast one, so this can't fail
        // unless the two disagree.
        match Number::parse(text.as_str()) {
            Some(number) => Ok(number),
            None => Err(Error::at(ErrorCode::InvalidNumber, start)),
        }
    }

    /// A fast path for a number that lies wholly inside the buffer and is
    /// valid. `None` sends it to the byte-at-a-time path, which also finds
    /// the exact place of any error.
    fn number_in_buffer(&mut self) -> Option<Number> {
        let start = self.pos;
        let mut end = start;
        while end < self.end {
            let b = self.buf[end];
            if b.is_ascii_digit() || b == b'-' || b == b'+' || b == b'.' || b == b'e' || b == b'E' {
                end += 1;
            } else {
                break;
            }
        }
        // At the buffer's end the number may go on in the next read.
        if end >= self.end || end - start > self.options.limits.max_number_chars {
            return None;
        }
        let text = &self.buf[start..end];
        if !crate::number::is_valid(text) {
            return None;
        }
        let digits = match std::str::from_utf8(text) {
            Ok(t) => String::from(t),
            Err(_) => return None,
        };
        self.pos = end;
        self.column = self.column.saturating_add(end - start);
        Some(Number::from_valid(digits))
    }

    fn require_digit(&mut self) -> Result<()> {
        match self.peek()? {
            Some(b) => {
                if b.is_ascii_digit() {
                    Ok(())
                } else {
                    Err(self.unexpected(ErrorCode::InvalidNumber))
                }
            }
            None => Err(Error::at(ErrorCode::UnexpectedEnd, self.here())),
        }
    }

    fn take_number_byte(&mut self, text: &mut String, start: Position) -> Result<()> {
        if text.len() >= self.options.limits.max_number_chars {
            return Err(Error::at(ErrorCode::NumberLimit, start));
        }
        text.push(char::from(self.buf[self.pos]));
        self.bump();
        Ok(())
    }

    fn take_digits(&mut self, text: &mut String, start: Position) -> Result<()> {
        while let Some(b) = self.peek()? {
            if !b.is_ascii_digit() {
                break;
            }
            self.take_number_byte(text, start)?;
        }
        Ok(())
    }

    /// Reads a string, from its opening quote to its closing one.
    fn string(&mut self) -> Result<String> {
        self.string_start = self.here();
        self.bump();
        self.scratch.clear();
        let max = self.options.limits.max_string_bytes;
        loop {
            // Copy a run of plain characters straight from the buffer,
            // checking each multi-byte character that lies wholly inside it.
            // Anything else goes to the slower paths below.
            let run_start = self.pos;
            let mut characters: usize = 0;
            let mut i = self.pos;
            let end = self.end;
            let buf = self.buf.as_slice();
            while i < end {
                let b = buf[i];
                if !STOPS_STRING_RUN[usize::from(b)] {
                    i += 1;
                    characters += 1;
                    continue;
                }
                if b < 0x80 {
                    break;
                }
                let length = match unicode::sequence_length(b) {
                    Some(l) => l,
                    None => break,
                };
                if i + length > end || unicode::check_sequence(&buf[i..i + length]).is_err() {
                    break;
                }
                i += length;
                characters += 1;
            }
            self.pos = i;
            let run = self.pos - run_start;
            if run > 0 {
                self.scratch.extend_from_slice(&self.buf[run_start..self.pos]);
                self.column = self.column.saturating_add(characters);
                if self.scratch.len() > max {
                    return Err(Error::at(ErrorCode::StringLimit, self.string_start));
                }
            }
            if self.pos >= self.end {
                if !self.fill()? {
                    return Err(Error::at(ErrorCode::UnterminatedString, self.string_start));
                }
                continue;
            }
            let b = self.buf[self.pos];
            if b == b'"' {
                self.bump();
                break;
            } else if b == b'\\' {
                self.escape()?;
            } else if b < 0x20 {
                return Err(self.unexpected(ErrorCode::ControlCharacter));
            } else {
                self.utf8_sequence()?;
            }
            if self.scratch.len() > max {
                return Err(Error::at(ErrorCode::StringLimit, self.string_start));
            }
        }
        // Copy out, so the scratch buffer keeps its capacity for the next
        // string.
        match std::str::from_utf8(self.scratch.as_slice()) {
            Ok(s) => Ok(String::from(s)),
            // Every byte was checked on the way in, so this can't happen.
            Err(_) => Err(Error::at(ErrorCode::InvalidUtf8, self.string_start)),
        }
    }

    /// Copies one multi-byte UTF-8 character into the string, checking it.
    fn utf8_sequence(&mut self) -> Result<()> {
        let at = self.here();
        let lead = self.buf[self.pos];
        let length = match unicode::sequence_length(lead) {
            Some(l) => l,
            None => return Err(Error::at(ErrorCode::InvalidUtf8, at)),
        };
        let mut sequence = [0u8; 4];
        sequence[0] = lead;
        self.pos += 1;
        let mut i = 1;
        while i < length {
            match self.peek()? {
                Some(b) => {
                    sequence[i] = b;
                    // A byte that isn't a continuation is left for the
                    // string's loop only if the sequence is fine, which it
                    // then isn't; either way the check below fails.
                    self.pos += 1;
                }
                None => return Err(Error::at(ErrorCode::InvalidUtf8, at)),
            }
            i += 1;
        }
        match unicode::check_sequence(&sequence[..length]) {
            Ok(_) => {
                self.scratch.extend_from_slice(&sequence[..length]);
                self.column = self.column.saturating_add(1);
                Ok(())
            }
            Err(_) => Err(Error::at(ErrorCode::InvalidUtf8, at)),
        }
    }

    fn push_char(&mut self, c: char) {
        let mut tmp = [0u8; 4];
        let encoded = c.encode_utf8(&mut tmp);
        self.scratch.extend_from_slice(encoded.as_bytes());
    }

    /// Reads an escape, from its backslash.
    fn escape(&mut self) -> Result<()> {
        let at = self.here();
        self.bump();
        let b = match self.peek()? {
            Some(b) => b,
            None => return Err(Error::at(ErrorCode::UnterminatedString, self.string_start)),
        };
        if b != b'u' {
            return self.simple_escape(at);
        }
        self.bump();
        let mut unit = self.hex4(at)?;
        let mut unit_at = at;
        loop {
            if unicode::is_low_surrogate(unit) {
                return self.lone_surrogate(unit_at);
            }
            if !unicode::is_high_surrogate(unit) {
                let c = char::from_u32(u32::from(unit)).unwrap_or(char::REPLACEMENT_CHARACTER);
                self.push_char(c);
                return Ok(());
            }
            // A high surrogate must be followed by \u and a low one.
            if self.peek()? != Some(b'\\') {
                return self.lone_surrogate(unit_at);
            }
            let next_at = self.here();
            self.bump();
            if self.peek()? != Some(b'u') {
                self.lone_surrogate(unit_at)?;
                return self.simple_escape(next_at);
            }
            self.bump();
            let second = self.hex4(next_at)?;
            if unicode::is_low_surrogate(second) {
                self.push_char(unicode::combine_surrogates(unit, second));
                return Ok(());
            }
            self.lone_surrogate(unit_at)?;
            unit = second;
            unit_at = next_at;
        }
    }

    /// Reads the letter of an escape other than `\u`, its backslash already
    /// consumed.
    fn simple_escape(&mut self, at: Position) -> Result<()> {
        let b = match self.peek()? {
            Some(b) => b,
            None => return Err(Error::at(ErrorCode::UnterminatedString, self.string_start)),
        };
        let decoded = match b {
            b'"' => b'"',
            b'\\' => b'\\',
            b'/' => b'/',
            b'b' => 0x08,
            b'f' => 0x0C,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            _ => {
                let found = self.current_char();
                return Err(Error::at(ErrorCode::InvalidEscape, at).with_found(found));
            }
        };
        self.scratch.push(decoded);
        self.bump();
        Ok(())
    }

    fn hex4(&mut self, at: Position) -> Result<u16> {
        let mut digits = [0u8; 4];
        let mut i = 0;
        while i < 4 {
            match self.peek()? {
                Some(b) => {
                    if unicode::hex_value(b).is_none() {
                        return Err(Error::at(ErrorCode::InvalidUnicodeEscape, at).with_found(self.current_char()));
                    }
                    digits[i] = b;
                    self.bump();
                }
                None => return Err(Error::at(ErrorCode::UnterminatedString, self.string_start)),
            }
            i += 1;
        }
        match unicode::hex4(&digits) {
            Some(v) => Ok(v),
            None => Err(Error::at(ErrorCode::InvalidUnicodeEscape, at)),
        }
    }

    fn lone_surrogate(&mut self, at: Position) -> Result<()> {
        match self.options.lone_surrogates {
            LoneSurrogates::Error => Err(Error::at(ErrorCode::LoneSurrogate, at)),
            LoneSurrogates::Replace => {
                self.push_char(char::REPLACEMENT_CHARACTER);
                Ok(())
            }
        }
    }
}

impl<'a> Reader<&'a [u8]> {
    /// A reader over bytes in memory.
    pub fn from_slice(bytes: &'a [u8], options: Options) -> Reader<&'a [u8]> {
        Reader::with_options(bytes, options)
    }
}

impl<R: Read> Iterator for Reader<R> {
    type Item = Result<Event>;

    /// The events, then `None`. After an error, the error once and then
    /// `None`.
    fn next(&mut self) -> Option<Result<Event>> {
        if self.error.is_some() {
            return None;
        }
        match self.next_event() {
            Ok(Some(e)) => Some(Ok(e)),
            Ok(None) => None,
            Err(e) => Some(Err(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(text: &str) -> Result<Vec<Event>> {
        let mut reader = Reader::new(text.as_bytes());
        let mut out = Vec::new();
        while let Some(e) = reader.next_event()? {
            out.push(e);
        }
        Ok(out)
    }

    fn error(text: &str) -> Error {
        match events(text) {
            Ok(e) => panic!("{text:?} should fail, gave {e:?}"),
            Err(e) => e,
        }
    }

    /// A reader that hands out one byte per read, to cut every token.
    struct Trickle<'a>(&'a [u8]);

    impl Read for Trickle<'_> {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() || out.is_empty() {
                return Ok(0);
            }
            out[0] = self.0[0];
            self.0 = &self.0[1..];
            Ok(1)
        }
    }

    #[test]
    fn events_of_a_document() {
        let got = events(
            r#" {"a": [1, -2.5e3, "x\n\u00e9\ud83d\ude00"], "b": {}, "c": [], "d": null, "e": true, "f": false} "#,
        )
        .unwrap();
        let want = vec![
            Event::BeginObject,
            Event::Key("a".into()),
            Event::BeginArray,
            Event::Number(Number::from(1)),
            Event::Number(Number::parse("-2.5e3").unwrap()),
            Event::String("x\né😀".into()),
            Event::EndArray,
            Event::Key("b".into()),
            Event::BeginObject,
            Event::EndObject,
            Event::Key("c".into()),
            Event::BeginArray,
            Event::EndArray,
            Event::Key("d".into()),
            Event::Null,
            Event::Key("e".into()),
            Event::Bool(true),
            Event::Key("f".into()),
            Event::Bool(false),
            Event::EndObject,
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn same_events_when_input_arrives_a_byte_at_a_time() {
        let text = "{\"key\": [\"h\u{e9}llo \u{1F600}\", 12.5e-3, \"\\ud83d\\ude00\\n\"], \"n\": null}";
        let whole = events(text).unwrap();
        let mut reader = Reader::new(Trickle(text.as_bytes()));
        let mut trickled = Vec::new();
        while let Some(e) = reader.next_event().unwrap() {
            trickled.push(e);
        }
        assert_eq!(whole, trickled);
    }

    #[test]
    fn positions_count_lines_and_characters() {
        let e = error("{\n  \"é\": [1,]\n}");
        assert_eq!(e.code(), ErrorCode::TrailingComma);
        assert_eq!((e.line(), e.column()), (2, 10));
        let e = error("[1, 2\n  3]");
        assert_eq!(e.code(), ErrorCode::ExpectedCommaOrBracket);
        assert_eq!((e.line(), e.column(), e.found()), (2, 3, Some('3')));
    }

    #[test]
    fn error_codes() {
        let cases: [(&str, ErrorCode); 26] = [
            ("", ErrorCode::EmptyInput),
            ("   \n ", ErrorCode::EmptyInput),
            ("[1, 2", ErrorCode::UnexpectedEnd),
            ("{\"a\"", ErrorCode::UnexpectedEnd),
            ("[}", ErrorCode::ExpectedValue),
            ("{'a': 1}", ErrorCode::ExpectedKey),
            ("{a: 1}", ErrorCode::ExpectedKey),
            ("{\"a\" 1}", ErrorCode::ExpectedColon),
            ("[1 2]", ErrorCode::ExpectedCommaOrBracket),
            ("{\"a\": 1 \"b\": 2}", ErrorCode::ExpectedCommaOrBrace),
            ("[1,]", ErrorCode::TrailingComma),
            ("{\"a\": 1,}", ErrorCode::TrailingComma),
            ("1 2", ErrorCode::TrailingContent),
            ("tru", ErrorCode::UnexpectedEnd),
            ("trUe", ErrorCode::InvalidLiteral),
            ("01", ErrorCode::InvalidNumber),
            ("1.", ErrorCode::UnexpectedEnd),
            ("1.x", ErrorCode::InvalidNumber),
            ("-a", ErrorCode::InvalidNumber),
            ("\"abc", ErrorCode::UnterminatedString),
            ("\"a\tb\"", ErrorCode::ControlCharacter),
            ("\"\\x41\"", ErrorCode::InvalidEscape),
            ("\"\\u12G4\"", ErrorCode::InvalidUnicodeEscape),
            ("\"\\ud800\"", ErrorCode::LoneSurrogate),
            ("\"\\udc00\\ud800\"", ErrorCode::LoneSurrogate),
            ("NaN", ErrorCode::ExpectedValue),
        ];
        for (text, code) in cases {
            assert_eq!(error(text).code(), code, "{text:?}");
        }
    }

    #[test]
    fn invalid_utf8_is_refused() {
        let mut reader = Reader::new(&b"[\"a\xC3\x28\"]"[..]);
        assert_eq!(reader.next_event().unwrap(), Some(Event::BeginArray));
        let e = reader.next_event().unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidUtf8);
        assert_eq!(e.offset(), 3);
        // Errors stick.
        assert_eq!(reader.next_event().unwrap_err(), e);
    }

    #[test]
    fn lone_surrogates_can_be_replaced() {
        let options = Options::default().with_lone_surrogates(LoneSurrogates::Replace);
        let mut reader = Reader::with_options(&b"\"a\\ud800b\\ud800\\u0041\\udc00\\ud83d\\n\""[..], options);
        assert_eq!(reader.next_event().unwrap(), Some(Event::String("a\u{FFFD}b\u{FFFD}A\u{FFFD}\u{FFFD}\n".into())));
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        assert_eq!(events("\u{feff}[1]").unwrap().len(), 3);
        assert_eq!(error("\u{feff}").code(), ErrorCode::EmptyInput);
        assert_eq!(error("[\u{feff}1]").code(), ErrorCode::ExpectedValue);
    }

    #[test]
    fn duplicate_keys_can_be_refused() {
        let mut reader = Reader::with_options(&b"{\"a\": 1, \"b\": {\"a\": 2}, \"a\": 3}"[..], Options::strict());
        let mut last = Ok(None);
        for _ in 0..12 {
            last = reader.next_event();
            if last.is_err() {
                break;
            }
        }
        let e = last.unwrap_err();
        assert_eq!(e.code(), ErrorCode::DuplicateKey);
        assert_eq!(e.column(), 25);
    }

    #[test]
    fn limits() {
        let deep = Options::default().with_limits(crate::Limits { max_depth: 3, ..crate::Limits::default() });
        assert!(crate::validate(b"[[[1]]]", &deep).is_ok());
        assert_eq!(crate::validate(b"[[[[1]]]]", &deep).unwrap_err().code(), ErrorCode::DepthLimit);

        let short = Options::default().with_limits(crate::Limits { max_string_bytes: 3, ..crate::Limits::default() });
        assert!(crate::validate(b"\"abc\"", &short).is_ok());
        assert_eq!(crate::validate(b"\"abcd\"", &short).unwrap_err().code(), ErrorCode::StringLimit);

        let digits = Options::default().with_limits(crate::Limits { max_number_chars: 3, ..crate::Limits::default() });
        assert!(crate::validate(b"-12", &digits).is_ok());
        assert_eq!(crate::validate(b"1234", &digits).unwrap_err().code(), ErrorCode::NumberLimit);

        let small = Options::default().with_limits(crate::Limits { max_input_bytes: 4, ..crate::Limits::default() });
        assert!(crate::validate(b"[11]", &small).is_ok());
        assert_eq!(crate::validate(b"[111]", &small).unwrap_err().code(), ErrorCode::InputLimit);
    }

    #[test]
    fn a_million_open_brackets_fail_cleanly() {
        let text = vec![b'['; 1_000_000];
        let e = crate::validate(&text, &Options::default().with_limits(crate::Limits::none())).unwrap_err();
        assert_eq!(e.code(), ErrorCode::UnexpectedEnd);
        let e = crate::validate(&text, &Options::default()).unwrap_err();
        assert_eq!(e.code(), ErrorCode::DepthLimit);
    }

    #[test]
    fn streams_of_values() {
        let options = Options::default().with_multiple_values(true);
        let mut reader = Reader::with_options(&b"{\"a\":1}\n[2]\n3 \"x\"\n"[..], options.clone());
        let mut values = Vec::new();
        while let Some(v) = reader.next_value().unwrap() {
            values.push(v.to_string());
        }
        assert_eq!(values, ["{\"a\":1}", "[2]", "3", "\"x\""]);
        assert!(crate::validate(b"", &options).is_ok());
    }

    #[test]
    fn skipping_values() {
        let mut reader = Reader::new(&b"[{\"a\": [1, 2]}, 3, [], 4]"[..]);
        assert_eq!(reader.next_event().unwrap(), Some(Event::BeginArray));
        assert!(reader.skip_value().unwrap());
        assert_eq!(reader.next_value().unwrap(), Some(Value::from(3)));
        assert!(reader.skip_value().unwrap());
        assert_eq!(reader.next_value().unwrap(), Some(Value::from(4)));
        assert!(!reader.skip_value().unwrap());
        assert_eq!(reader.next_event().unwrap(), None);
    }
}
