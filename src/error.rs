//! Errors, positions and code frames.

use std::fmt;

/// What went wrong. Each code has a stable kebab-case [`name`](ErrorCode::name)
/// for tools to match on, such as `trailing-comma`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// The input holds no value, only whitespace or nothing at all.
    EmptyInput,
    /// The input stops in the middle of a value.
    UnexpectedEnd,
    /// A character that can't start a value.
    ExpectedValue,
    /// An object key that isn't a double-quoted string.
    ExpectedKey,
    /// A key that isn't followed by `:`.
    ExpectedColon,
    /// Something other than `,` or `]` after an array element.
    ExpectedCommaOrBracket,
    /// Something other than `,` or `}` after an object member.
    ExpectedCommaOrBrace,
    /// A `,` right before `]` or `}`.
    TrailingComma,
    /// More text after the value.
    TrailingContent,
    /// A misspelled `true`, `false` or `null`.
    InvalidLiteral,
    /// A number that breaks JSON's grammar, such as `01`, `1.` or `+1`.
    InvalidNumber,
    /// A string that never ends.
    UnterminatedString,
    /// A raw control character (U+0000 to U+001F) inside a string.
    ControlCharacter,
    /// A backslash escape that JSON doesn't have, such as `\x` or `\'`.
    InvalidEscape,
    /// A `\u` escape without four hexadecimal digits.
    InvalidUnicodeEscape,
    /// A `\u` escape of half a surrogate pair.
    LoneSurrogate,
    /// Bytes that aren't valid UTF-8.
    InvalidUtf8,
    /// The same key twice in one object, under [`DuplicateKeys::Error`](crate::DuplicateKeys::Error).
    DuplicateKey,
    /// Nesting deeper than [`Limits::max_depth`](crate::Limits::max_depth).
    DepthLimit,
    /// A string longer than [`Limits::max_string_bytes`](crate::Limits::max_string_bytes).
    StringLimit,
    /// A number longer than [`Limits::max_number_chars`](crate::Limits::max_number_chars).
    NumberLimit,
    /// More input than [`Limits::max_input_bytes`](crate::Limits::max_input_bytes).
    InputLimit,
    /// Reading the input failed.
    Io,
    /// A JSON Pointer that breaks RFC 6901's syntax.
    InvalidPointer,
    /// A JSON Pointer that names nothing in the document.
    PointerNotFound,
    /// A JSON Patch document that breaks RFC 6902's rules.
    InvalidPatch,
    /// A JSON Patch operation that can't be applied.
    PatchFailed,
    /// A JSON Patch `test` operation whose value differs.
    TestFailed,
    /// A number too large for an IEEE 754 double, which RFC 8785 needs.
    NumberOutOfRange,
    /// Repair found something it can't fix.
    Unrepairable,
}

impl ErrorCode {
    /// The stable name of the code, such as `trailing-comma`.
    pub fn name(self) -> &'static str {
        match self {
            ErrorCode::EmptyInput => "empty-input",
            ErrorCode::UnexpectedEnd => "unexpected-end",
            ErrorCode::ExpectedValue => "expected-value",
            ErrorCode::ExpectedKey => "expected-key",
            ErrorCode::ExpectedColon => "expected-colon",
            ErrorCode::ExpectedCommaOrBracket => "expected-comma-or-bracket",
            ErrorCode::ExpectedCommaOrBrace => "expected-comma-or-brace",
            ErrorCode::TrailingComma => "trailing-comma",
            ErrorCode::TrailingContent => "trailing-content",
            ErrorCode::InvalidLiteral => "invalid-literal",
            ErrorCode::InvalidNumber => "invalid-number",
            ErrorCode::UnterminatedString => "unterminated-string",
            ErrorCode::ControlCharacter => "control-character",
            ErrorCode::InvalidEscape => "invalid-escape",
            ErrorCode::InvalidUnicodeEscape => "invalid-unicode-escape",
            ErrorCode::LoneSurrogate => "lone-surrogate",
            ErrorCode::InvalidUtf8 => "invalid-utf8",
            ErrorCode::DuplicateKey => "duplicate-key",
            ErrorCode::DepthLimit => "depth-limit",
            ErrorCode::StringLimit => "string-limit",
            ErrorCode::NumberLimit => "number-limit",
            ErrorCode::InputLimit => "input-limit",
            ErrorCode::Io => "io",
            ErrorCode::InvalidPointer => "invalid-pointer",
            ErrorCode::PointerNotFound => "pointer-not-found",
            ErrorCode::InvalidPatch => "invalid-patch",
            ErrorCode::PatchFailed => "patch-failed",
            ErrorCode::TestFailed => "test-failed",
            ErrorCode::NumberOutOfRange => "number-out-of-range",
            ErrorCode::Unrepairable => "unrepairable",
        }
    }

    /// A one-line description of the problem.
    pub fn summary(self) -> &'static str {
        match self {
            ErrorCode::EmptyInput => "the input holds no JSON value",
            ErrorCode::UnexpectedEnd => "the input ends in the middle of a value",
            ErrorCode::ExpectedValue => "expected a value",
            ErrorCode::ExpectedKey => "expected a double-quoted key",
            ErrorCode::ExpectedColon => "expected ':' after the key",
            ErrorCode::ExpectedCommaOrBracket => "expected ',' or ']' after an array element",
            ErrorCode::ExpectedCommaOrBrace => "expected ',' or '}' after an object member",
            ErrorCode::TrailingComma => "trailing comma",
            ErrorCode::TrailingContent => "unexpected text after the JSON value",
            ErrorCode::InvalidLiteral => "invalid literal",
            ErrorCode::InvalidNumber => "invalid number",
            ErrorCode::UnterminatedString => "unterminated string",
            ErrorCode::ControlCharacter => "unescaped control character in a string",
            ErrorCode::InvalidEscape => "invalid escape sequence",
            ErrorCode::InvalidUnicodeEscape => "invalid \\u escape",
            ErrorCode::LoneSurrogate => "unpaired UTF-16 surrogate",
            ErrorCode::InvalidUtf8 => "invalid UTF-8",
            ErrorCode::DuplicateKey => "duplicate key",
            ErrorCode::DepthLimit => "nesting is too deep",
            ErrorCode::StringLimit => "string is too long",
            ErrorCode::NumberLimit => "number is too long",
            ErrorCode::InputLimit => "input is too large",
            ErrorCode::Io => "could not read the input",
            ErrorCode::InvalidPointer => "invalid JSON Pointer",
            ErrorCode::PointerNotFound => "JSON Pointer names nothing",
            ErrorCode::InvalidPatch => "invalid JSON Patch",
            ErrorCode::PatchFailed => "JSON Patch operation failed",
            ErrorCode::TestFailed => "JSON Patch test failed",
            ErrorCode::NumberOutOfRange => "number is out of range for a double",
            ErrorCode::Unrepairable => "the input can't be repaired",
        }
    }

    /// Advice on how to fix the most common cause, if there is any.
    pub fn hint(self) -> Option<&'static str> {
        match self {
            ErrorCode::TrailingComma => Some("JSON doesn't allow a comma after the last element; remove it"),
            ErrorCode::ExpectedKey => Some("object keys must be in double quotes, like \"key\""),
            ErrorCode::ExpectedCommaOrBracket | ErrorCode::ExpectedCommaOrBrace => {
                Some("is a comma missing between two elements?")
            }
            ErrorCode::InvalidNumber => {
                Some("JSON numbers have no leading '+', no leading zeros, no hex, and need digits on both sides of '.'")
            }
            ErrorCode::InvalidEscape => {
                Some("JSON escapes are \\\" \\\\ \\/ \\b \\f \\n \\r \\t and \\uXXXX; write \\\\ for a backslash")
            }
            ErrorCode::ControlCharacter => Some("escape it, for example \\n for a newline or \\t for a tab"),
            ErrorCode::UnterminatedString => Some("add the closing double quote"),
            ErrorCode::UnexpectedEnd => Some("the input may be truncated, or a bracket or quote is missing"),
            ErrorCode::LoneSurrogate => {
                Some("pair a high surrogate (\\uD800-\\uDBFF) with a low one (\\uDC00-\\uDFFF)")
            }
            ErrorCode::DuplicateKey => Some("each key may appear only once in an object"),
            ErrorCode::TrailingContent => Some("a JSON text holds exactly one value; wrap several in an array"),
            ErrorCode::DepthLimit | ErrorCode::StringLimit | ErrorCode::NumberLimit | ErrorCode::InputLimit => {
                Some("raise the limit in Limits if the input is trusted")
            }
            _ => None,
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A place in the input. `line` and `column` start at 1, and `column` counts
/// Unicode scalar values (characters), not bytes. `offset` is in bytes from
/// the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Position {
    /// Bytes from the start of the input.
    pub offset: usize,
    /// The line, from 1.
    pub line: usize,
    /// The character on the line, from 1.
    pub column: usize,
}

impl Position {
    /// The start of the input.
    pub const START: Position = Position { offset: 0, line: 1, column: 1 };
}

/// An error, with its code, where it happened (when that is known) and any
/// details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    code: ErrorCode,
    position: Option<Position>,
    found: Option<char>,
    detail: Option<String>,
}

impl Error {
    /// An error at a position in the input.
    pub fn at(code: ErrorCode, position: Position) -> Error {
        Error { code, position: Some(position), found: None, detail: None }
    }

    /// An error with no position, such as one from JSON Patch.
    pub fn new(code: ErrorCode) -> Error {
        Error { code, position: None, found: None, detail: None }
    }

    /// Adds the character that was found where something else was expected.
    pub fn with_found(mut self, found: Option<char>) -> Error {
        self.found = found;
        self
    }

    /// Adds details, such as the key that was repeated.
    pub fn with_detail<S: Into<String>>(mut self, detail: S) -> Error {
        self.detail = Some(detail.into());
        self
    }

    /// What went wrong.
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// Where it went wrong, if the error comes from reading input.
    pub fn position(&self) -> Option<Position> {
        self.position
    }

    /// The line, from 1, or 0 for an error with no position.
    pub fn line(&self) -> usize {
        match self.position {
            Some(p) => p.line,
            None => 0,
        }
    }

    /// The column in characters, from 1, or 0 for an error with no position.
    pub fn column(&self) -> usize {
        match self.position {
            Some(p) => p.column,
            None => 0,
        }
    }

    /// The byte offset, or 0 for an error with no position.
    pub fn offset(&self) -> usize {
        match self.position {
            Some(p) => p.offset,
            None => 0,
        }
    }

    /// The character found where something else was expected.
    pub fn found(&self) -> Option<char> {
        self.found
    }

    /// Details beyond the code, such as a repeated key or a pointer.
    pub fn detail(&self) -> Option<&str> {
        match &self.detail {
            Some(d) => Some(d.as_str()),
            None => None,
        }
    }

    /// The error's message, without its position: the summary, what was
    /// found, and any details.
    pub fn message(&self) -> String {
        let mut text = String::from(self.code.summary());
        if let Some(c) = self.found {
            text.push_str(", found ");
            text.push_str(describe_char(c).as_str());
        }
        if let Some(d) = &self.detail {
            text.push_str(": ");
            text.push_str(d.as_str());
        }
        text
    }

    /// Advice on fixing it, if there is any.
    pub fn hint(&self) -> Option<&'static str> {
        self.code.hint()
    }

    /// A code frame that points at the error in `source`, which must be the
    /// input that was parsed. Empty for an error with no position.
    pub fn frame(&self, source: &[u8]) -> String {
        match self.position {
            Some(p) => frame(source, p, self.message().as_str()),
            None => String::new(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message().as_str())?;
        if let Some(p) = self.position {
            write!(f, " at line {}, column {}", p.line, p.column)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

/// How a character is shown in a message: printable ones in quotes, others by
/// code point.
fn describe_char(c: char) -> String {
    let code = c as u32;
    if code < 0x20 || code == 0x7f || (0x80..0xa0).contains(&code) || c == '\u{feff}' {
        format!("U+{code:04X}")
    } else if c == '\'' {
        String::from("\"'\"")
    } else {
        format!("'{c}'")
    }
}

/// The position of a byte offset in `source`. An offset past the end gives
/// the position just after the last byte.
pub fn locate(source: &[u8], offset: usize) -> Position {
    let end = if offset < source.len() { offset } else { source.len() };
    let mut line: usize = 1;
    let mut column: usize = 1;
    let mut i = 0;
    while i < end {
        let b = source[i];
        if b == b'\n' {
            line = line.saturating_add(1);
            column = 1;
        } else if b & 0xC0 != 0x80 {
            column = column.saturating_add(1);
        }
        i += 1;
    }
    Position { offset: end, line, column }
}

/// The most characters of one line that a frame shows.
const FRAME_WIDTH: usize = 100;

/// Renders a code frame: the line before, the line at `position` with a
/// caret under the column, and the message. Long lines are cut around the
/// column.
///
/// ```text
///   1 | {
/// > 2 |   "a": [1, 2,]
///     |             ^ trailing comma
/// ```
pub fn frame(source: &[u8], position: Position, message: &str) -> String {
    let lines = split_lines(source);
    let index = if position.line == 0 { 0 } else { position.line - 1 };
    if index >= lines.len() {
        return String::new();
    }
    let gutter = digits(index + 1);
    let mut out = String::new();
    if index > 0 {
        let before = lines[index - 1];
        let shown = window(before, 0);
        push_gutter(&mut out, Some(index), gutter, false);
        out.push_str(shown.0.as_str());
        out.push('\n');
    }
    let column = if position.column == 0 { 0 } else { position.column - 1 };
    let (shown, caret) = window(lines[index], column);
    push_gutter(&mut out, Some(index + 1), gutter, true);
    out.push_str(shown.as_str());
    out.push('\n');
    push_gutter(&mut out, None, gutter, false);
    for _ in 0..caret {
        out.push(' ');
    }
    out.push_str("^ ");
    out.push_str(message);
    out.push('\n');
    out
}

fn push_gutter(out: &mut String, number: Option<usize>, width: usize, marked: bool) {
    out.push_str(if marked { "> " } else { "  " });
    let text = match number {
        Some(n) => n.to_string(),
        None => String::new(),
    };
    for _ in text.len()..width {
        out.push(' ');
    }
    out.push_str(text.as_str());
    out.push_str(" | ");
}

fn digits(mut n: usize) -> usize {
    let mut count = 1;
    while n >= 10 {
        n /= 10;
        count += 1;
    }
    count
}

fn split_lines(source: &[u8]) -> Vec<&[u8]> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < source.len() {
        if source[i] == b'\n' {
            let mut end = i;
            if end > start && source[end - 1] == b'\r' {
                end -= 1;
            }
            lines.push(&source[start..end]);
            start = i + 1;
        }
        i += 1;
    }
    lines.push(&source[start..]);
    lines
}

/// The visible part of a line and the caret's column in it. Control
/// characters show as spaces, so the caret stays aligned.
fn window(line: &[u8], column: usize) -> (String, usize) {
    let text = String::from_utf8_lossy(line);
    let chars: Vec<char> = text.chars().collect();
    let mut start = 0;
    let mut end = chars.len();
    if chars.len() > FRAME_WIDTH {
        let half = FRAME_WIDTH / 2;
        start = column.saturating_sub(half);
        end = start.saturating_add(FRAME_WIDTH);
        if end > chars.len() {
            end = chars.len();
            start = end.saturating_sub(FRAME_WIDTH);
        }
    }
    let mut shown = String::new();
    let mut caret = column.saturating_sub(start);
    if start > 0 {
        shown.push('…');
        caret += 1;
    }
    let mut i = start;
    while i < end {
        let c = chars[i];
        if (c as u32) < 0x20 || c == '\u{7f}' {
            shown.push(' ');
        } else {
            shown.push(c);
        }
        i += 1;
    }
    if end < chars.len() {
        shown.push('…');
    }
    (shown, caret)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locate_counts_characters_not_bytes() {
        let source = "{\n  \"é\": x".as_bytes();
        let offset = source.len() - 1;
        let p = locate(source, offset);
        assert_eq!((p.line, p.column), (2, 8));
    }

    #[test]
    fn frame_points_at_the_column() {
        let source = b"{\n  \"a\": [1, 2,]\n}";
        // The comma after 2 is the 13th character of line 2.
        let p = Position { offset: 0, line: 2, column: 13 };
        let text = frame(source, p, "trailing comma");
        assert_eq!(text, "  1 | {\n> 2 |   \"a\": [1, 2,]\n    |             ^ trailing comma\n");
    }

    #[test]
    fn frame_cuts_long_lines_around_the_column() {
        let mut line = String::from("[");
        for _ in 0..500 {
            line.push_str("1,");
        }
        line.push(']');
        let column = line.len() - 1;
        let p = Position { offset: column - 1, line: 1, column };
        let text = frame(line.as_bytes(), p, "trailing comma");
        let first = text.lines().next().unwrap_or("");
        assert!(first.chars().count() < 120, "{first}");
        assert!(first.contains('…'));
    }

    #[test]
    fn messages_include_what_was_found() {
        let e = Error::at(ErrorCode::ExpectedValue, Position::START).with_found(Some('}'));
        assert_eq!(e.to_string(), "expected a value, found '}' at line 1, column 1");
        let e = Error::at(ErrorCode::ExpectedValue, Position::START).with_found(Some('\u{1}'));
        assert_eq!(e.message(), "expected a value, found U+0001");
    }

    #[test]
    fn every_code_has_a_distinct_name() {
        let codes = [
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
        ];
        let mut names: Vec<&str> = codes.iter().map(|c| c.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), codes.len());
    }
}
