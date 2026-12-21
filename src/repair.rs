//! Opt-in repair of broken JSON, with a record of every change.
//!
//! [`repair`] turns text that is almost JSON, such as hand-edited config,
//! JavaScript object literals, Python `repr` output or a language model's
//! answer, into valid JSON, and lists each [`Fix`] it made. It never guesses
//! silently: if the input is already valid JSON, it comes back byte for byte
//! with no fixes, and anything it can't fix is an error, not a guess.
//!
//! ```
//! use rattlejson::repair::{repair, FixKind};
//!
//! let repaired = repair("{name: 'Ada', tags: ['a', 'b',], // comment\n active: True}").unwrap();
//! assert_eq!(repaired.text, "{\"name\": \"Ada\", \"tags\": [\"a\", \"b\"], \n \"active\": true}");
//! let kinds: Vec<FixKind> = repaired.fixes.iter().map(|f| f.kind).collect();
//! assert_eq!(kinds, [
//!     FixKind::UnquotedKey, FixKind::SingleQuotes, FixKind::UnquotedKey, FixKind::SingleQuotes,
//!     FixKind::SingleQuotes, FixKind::TrailingComma, FixKind::Comment, FixKind::UnquotedKey,
//!     FixKind::PythonLiteral,
//! ]);
//! ```
//!
//! What it fixes:
//!
//! | Input | Becomes |
//! |---|---|
//! | `// line`, `/* block */` and `# line` comments | removed |
//! | trailing and repeated commas | removed |
//! | a missing comma between elements, or a missing colon | inserted |
//! | `'single'` and `“curly”` quotes | `"double"` quotes |
//! | unquoted keys, `{a: 1}` | `{"a": 1}` |
//! | unquoted string values, `{status: active}` | `"active"` |
//! | `True`, `False`, `None`, `undefined` | `true`, `false`, `null`, `null` |
//! | `NaN`, `Infinity`, `-Infinity` | `null` |
//! | `+1`, `01`, `.5`, `5.`, `0x1F`, `1_000` | `1`, `1`, `0.5`, `5`, `31`, `1000` |
//! | raw control characters in strings | escaped |
//! | `\'`, `\xHH` and unknown escapes such as `\d` | `'`, `\u00HH`, `\\d` |
//! | truncated input: open strings, arrays and objects, `tru` | closed, `true` |
//! | `]` closing an object, `}` closing an array | the right bracket |
//! | a byte order mark (except at the very start, where JSON allows one), Markdown code fences, other Unicode spaces | removed |

use crate::error::{Error, ErrorCode, Position, locate};
use crate::options::{DuplicateKeys, Limits, LoneSurrogates, Options};
use crate::write::write_string;

/// Deepest nesting that repair accepts. Repair recurses on the input's
/// nesting, so it has a cap of its own whatever the limits say.
const MAX_REPAIR_DEPTH: usize = 1024;

/// The kinds of change that repair makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FixKind {
    /// Removed a byte order mark.
    ByteOrderMark,
    /// Removed a Markdown code fence such as ```` ```json ````.
    CodeFence,
    /// Removed a comment.
    Comment,
    /// Replaced a whitespace character that JSON doesn't allow, such as a
    /// no-break space, with a space.
    Whitespace,
    /// Removed a comma before `]` or `}`.
    TrailingComma,
    /// Removed a comma with no element before it.
    ExtraComma,
    /// Inserted a comma between two elements.
    MissingComma,
    /// Inserted a colon between a key and its value, or replaced `=`.
    MissingColon,
    /// Changed single quotes to double quotes.
    SingleQuotes,
    /// Changed curly quotes to double quotes.
    SmartQuotes,
    /// Put a bare key in double quotes.
    UnquotedKey,
    /// Put a bare word value in double quotes.
    UnquotedString,
    /// Changed Python's `True`, `False` or `None` (or another spelling).
    PythonLiteral,
    /// Changed `undefined` to `null`.
    Undefined,
    /// Changed `NaN` or an infinity, which JSON can't hold, to `null`.
    NonFiniteNumber,
    /// Respelled a number in JSON's grammar.
    NumberFormat,
    /// Escaped a raw control character in a string.
    ControlCharacter,
    /// Changed an escape that JSON doesn't have.
    InvalidEscape,
    /// Closed a string at the end of the input.
    UnclosedString,
    /// Closed an array or object at the end of the input.
    UnclosedContainer,
    /// Changed `]` to `}` or the other way round, to match.
    MismatchedBracket,
    /// Removed a closing bracket with nothing open.
    StrayBracket,
    /// Inserted `null` where a value was missing.
    MissingValue,
    /// Completed `true`, `false` or `null` cut off at the end of the input.
    TruncatedLiteral,
}

impl FixKind {
    /// A stable kebab-case name, such as `trailing-comma`.
    pub fn name(self) -> &'static str {
        match self {
            FixKind::ByteOrderMark => "byte-order-mark",
            FixKind::CodeFence => "code-fence",
            FixKind::Comment => "comment",
            FixKind::Whitespace => "whitespace",
            FixKind::TrailingComma => "trailing-comma",
            FixKind::ExtraComma => "extra-comma",
            FixKind::MissingComma => "missing-comma",
            FixKind::MissingColon => "missing-colon",
            FixKind::SingleQuotes => "single-quotes",
            FixKind::SmartQuotes => "smart-quotes",
            FixKind::UnquotedKey => "unquoted-key",
            FixKind::UnquotedString => "unquoted-string",
            FixKind::PythonLiteral => "python-literal",
            FixKind::Undefined => "undefined",
            FixKind::NonFiniteNumber => "non-finite-number",
            FixKind::NumberFormat => "number-format",
            FixKind::ControlCharacter => "control-character",
            FixKind::InvalidEscape => "invalid-escape",
            FixKind::UnclosedString => "unclosed-string",
            FixKind::UnclosedContainer => "unclosed-container",
            FixKind::MismatchedBracket => "mismatched-bracket",
            FixKind::StrayBracket => "stray-bracket",
            FixKind::MissingValue => "missing-value",
            FixKind::TruncatedLiteral => "truncated-literal",
        }
    }

    /// What the fix does, in a few words.
    pub fn summary(self) -> &'static str {
        match self {
            FixKind::ByteOrderMark => "removed a byte order mark",
            FixKind::CodeFence => "removed a Markdown code fence",
            FixKind::Comment => "removed a comment",
            FixKind::Whitespace => "replaced non-JSON whitespace with a space",
            FixKind::TrailingComma => "removed a trailing comma",
            FixKind::ExtraComma => "removed an extra comma",
            FixKind::MissingComma => "inserted a missing comma",
            FixKind::MissingColon => "inserted a missing colon",
            FixKind::SingleQuotes => "changed single quotes to double quotes",
            FixKind::SmartQuotes => "changed curly quotes to double quotes",
            FixKind::UnquotedKey => "quoted a bare key",
            FixKind::UnquotedString => "quoted a bare word",
            FixKind::PythonLiteral => "respelled a literal in JSON",
            FixKind::Undefined => "changed undefined to null",
            FixKind::NonFiniteNumber => "changed a non-finite number to null",
            FixKind::NumberFormat => "respelled a number in JSON's grammar",
            FixKind::ControlCharacter => "escaped a control character",
            FixKind::InvalidEscape => "changed an escape that JSON doesn't have",
            FixKind::UnclosedString => "closed a string cut off at the end",
            FixKind::UnclosedContainer => "closed a bracket left open at the end",
            FixKind::MismatchedBracket => "changed a closing bracket to match its opener",
            FixKind::StrayBracket => "removed a closing bracket with nothing open",
            FixKind::MissingValue => "inserted null for a missing value",
            FixKind::TruncatedLiteral => "completed a literal cut off at the end",
        }
    }
}

/// One change that repair made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What kind of change.
    pub kind: FixKind,
    /// Where in the input, which is also where `removed` was.
    pub position: Position,
    /// The input text that was removed (empty for an insertion).
    pub removed: String,
    /// The text put in its place (empty for a removal).
    pub inserted: String,
}

impl Fix {
    /// A one-line description, such as `removed a trailing comma: "," → ""`.
    pub fn description(&self) -> String {
        format!("{}: {:?} → {:?}", self.kind.summary(), self.removed, self.inserted)
    }
}

/// Repaired text and the changes that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repaired {
    /// Valid JSON.
    pub text: String,
    /// Every change, in the order of the input.
    pub fixes: Vec<Fix>,
}

impl Repaired {
    /// Whether anything was changed.
    pub fn changed(&self) -> bool {
        !self.fixes.is_empty()
    }
}

/// Repairs `text` into valid JSON. See the [module](self) for what it fixes.
///
/// Fails with the position of the first problem it can't fix, such as text
/// after the value or nesting past the depth limit.
pub fn repair(text: &str) -> Result<Repaired, Error> {
    repair_with(text, &Limits::default())
}

/// Repairs bytes, which must be UTF-8: invalid UTF-8 is an error at the
/// first bad byte, not something to guess about.
pub fn repair_bytes(bytes: &[u8], limits: &Limits) -> Result<Repaired, Error> {
    if let Err(at) = crate::unicode::validate(bytes) {
        return Err(Error::at(ErrorCode::InvalidUtf8, locate(bytes, at)));
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => repair_with(text, limits),
        Err(e) => Err(Error::at(ErrorCode::InvalidUtf8, locate(bytes, e.valid_up_to()))),
    }
}

/// Repairs with the given limits. Only `max_depth` and `max_input_bytes`
/// apply to repair itself; the depth is capped at 1,024 in any case, since
/// repair recurses.
pub fn repair_with(text: &str, limits: &Limits) -> Result<Repaired, Error> {
    if text.len() > limits.max_input_bytes {
        return Err(Error::at(ErrorCode::InputLimit, locate(text.as_bytes(), limits.max_input_bytes)));
    }
    let mut r = Repairer {
        src: text,
        pos: 0,
        end: text.len(),
        out: String::with_capacity(text.len() + 16),
        fixes: Vec::new(),
        max_depth: if limits.max_depth < MAX_REPAIR_DEPTH { limits.max_depth } else { MAX_REPAIR_DEPTH },
    };
    r.document()?;
    let fixes = r.located_fixes();
    // Check the result with the real parser. Lone surrogate escapes and
    // repeated keys are valid JSON that repair leaves alone.
    let check = Options {
        limits: Limits::none(),
        duplicate_keys: DuplicateKeys::Keep,
        lone_surrogates: LoneSurrogates::Replace,
        multiple_values: false,
    };
    if let Err(e) = crate::validate(r.out.as_bytes(), &check) {
        return Err(Error::new(ErrorCode::Unrepairable)
            .with_detail(format!("repair produced invalid JSON ({e}); please report this")));
    }
    Ok(Repaired { text: r.out, fixes })
}

struct PendingFix {
    kind: FixKind,
    offset: usize,
    removed: String,
    inserted: String,
}

struct Repairer<'a> {
    src: &'a str,
    pos: usize,
    /// Where the JSON ends: the end of the input, or a closing code fence.
    end: usize,
    out: String,
    fixes: Vec<PendingFix>,
    max_depth: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Double,
    Single,
    Curly,
}

fn is_json_space(c: char) -> bool {
    c == ' ' || c == '\t' || c == '\n' || c == '\r'
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn is_key_char(c: char) -> bool {
    is_word_char(c) || c == '-' || c == '.'
}

const LITERALS: [&str; 3] = ["true", "false", "null"];

impl Repairer<'_> {
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_at(&self, skip: usize) -> Option<char> {
        self.rest().chars().nth(skip)
    }

    fn rest(&self) -> &str {
        &self.src[self.pos..self.end]
    }

    /// The JSON part of the input, without a closing code fence.
    fn body(&self) -> &str {
        &self.src[..self.end]
    }

    /// Copies one character to the output unchanged.
    fn copy(&mut self) {
        if let Some(c) = self.peek() {
            self.out.push(c);
            self.pos += c.len_utf8();
        }
    }

    fn fix(&mut self, kind: FixKind, offset: usize, removed: &str, inserted: &str) {
        self.fixes.push(PendingFix { kind, offset, removed: String::from(removed), inserted: String::from(inserted) });
    }

    /// Removes `length` bytes of input, recording why.
    fn drop_input(&mut self, kind: FixKind, length: usize) {
        let start = self.pos;
        let removed = String::from(&self.src[start..start + length]);
        self.fix(kind, start, removed.as_str(), "");
        self.pos += length;
    }

    /// Inserts text that isn't in the input, recording why.
    fn insert(&mut self, kind: FixKind, text: &str) {
        let at = self.pos;
        self.fix(kind, at, "", text);
        self.out.push_str(text);
    }

    /// Closes a bracket left open at the end of the input, before any
    /// trailing whitespace, so that `[1, 2\n` becomes `[1, 2]\n`.
    fn close_at_end(&mut self, text: &str) {
        let at = self.pos;
        self.fix(FixKind::UnclosedContainer, at, "", text);
        let keep = self.out.trim_end_matches(is_json_space).len();
        self.out.insert_str(keep, text);
    }

    fn error(&self, code: ErrorCode) -> Error {
        Error::at(code, locate(self.src.as_bytes(), self.pos)).with_found(self.peek())
    }

    fn located_fixes(&self) -> Vec<Fix> {
        let mut order: Vec<usize> = (0..self.fixes.len()).collect();
        // Stable, so fixes at one offset keep the order they were made in.
        order.sort_by_key(|i| self.fixes[*i].offset);
        let bytes = self.src.as_bytes();
        let mut result = Vec::with_capacity(self.fixes.len());
        let mut line = 1;
        let mut column = 1;
        let mut at = 0;
        for i in order {
            let f = &self.fixes[i];
            while at < f.offset && at < bytes.len() {
                if bytes[at] == b'\n' {
                    line += 1;
                    column = 1;
                } else if bytes[at] & 0xC0 != 0x80 {
                    column += 1;
                }
                at += 1;
            }
            result.push(Fix {
                kind: f.kind,
                position: Position { offset: f.offset, line, column },
                removed: f.removed.clone(),
                inserted: f.inserted.clone(),
            });
        }
        result
    }

    // ----- structure -----

    fn document(&mut self) -> Result<(), Error> {
        // JSON allows a byte order mark at the very start, so it stays: valid
        // JSON must come back unchanged. Anywhere else, trivia removes it.
        if self.rest().starts_with('\u{feff}') {
            self.copy();
        }
        self.trivia();
        let mut fenced = false;
        if self.rest().starts_with("```") {
            let line_end = match self.rest().find('\n') {
                Some(i) => i + 1,
                None => self.rest().len(),
            };
            self.drop_input(FixKind::CodeFence, line_end);
            fenced = true;
            // The closing fence ends the JSON, even if brackets are open.
            if let Some(i) = self.rest().find("```") {
                self.end = self.pos + i;
            }
            self.trivia();
        }
        if self.pos >= self.end {
            return Err(Error::at(ErrorCode::EmptyInput, locate(self.src.as_bytes(), self.pos)));
        }
        self.value(0)?;
        loop {
            self.trivia();
            if self.pos >= self.end && self.end < self.src.len() {
                let at = self.end;
                let removed = String::from(&self.src[at..]);
                self.fix(FixKind::CodeFence, at, removed.as_str(), "");
                self.pos = self.src.len();
                self.end = self.src.len();
                return Ok(());
            }
            if self.rest().starts_with("```") && (fenced || self.rest()[3..].trim().is_empty()) {
                let length = match self.rest().find('\n') {
                    Some(i) => i,
                    None => self.rest().len(),
                };
                self.drop_input(FixKind::CodeFence, length);
                continue;
            }
            match self.peek() {
                Some(']') | Some('}') => self.drop_input(FixKind::StrayBracket, 1),
                Some(_) => return Err(self.error(ErrorCode::TrailingContent)),
                None => return Ok(()),
            }
        }
    }

    /// Copies whitespace; removes comments and replaces other spaces.
    fn trivia(&mut self) {
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => return,
            };
            if is_json_space(c) {
                self.copy();
            } else if c == '/' && self.peek_at(1) == Some('/') || c == '#' {
                let length = match self.rest().find('\n') {
                    Some(i) => i,
                    None => self.rest().len(),
                };
                let length =
                    if length > 0 && self.rest().as_bytes()[length - 1] == b'\r' { length - 1 } else { length };
                self.drop_input(FixKind::Comment, length);
            } else if c == '/' && self.peek_at(1) == Some('*') {
                let length = match self.rest()[2..].find("*/") {
                    Some(i) => i + 4,
                    None => self.rest().len(),
                };
                self.drop_input(FixKind::Comment, length);
            } else if c == '\u{feff}' {
                self.drop_input(FixKind::ByteOrderMark, c.len_utf8());
            } else if c.is_whitespace() {
                let at = self.pos;
                let removed = String::from(c);
                self.fix(FixKind::Whitespace, at, removed.as_str(), " ");
                self.pos += c.len_utf8();
                self.out.push(' ');
            } else {
                return;
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<(), Error> {
        let c = match self.peek() {
            Some(c) => c,
            None => {
                self.insert(FixKind::MissingValue, "null");
                return Ok(());
            }
        };
        match c {
            '{' => self.object(depth + 1),
            '[' => self.array(depth + 1),
            '"' => self.string(Quote::Double, false),
            '\'' => self.string(Quote::Single, false),
            '\u{201C}' | '\u{201D}' => self.string(Quote::Curly, false),
            '-' | '+' | '.' | '0'..='9' => self.number(),
            _ => {
                if is_word_char(c) {
                    self.word()
                } else {
                    Err(self.error(ErrorCode::ExpectedValue))
                }
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<(), Error> {
        if depth > self.max_depth {
            return Err(self.error(ErrorCode::DepthLimit));
        }
        self.copy();
        loop {
            self.trivia();
            match self.peek() {
                None => {
                    self.close_at_end("}");
                    return Ok(());
                }
                Some('}') => {
                    self.copy();
                    return Ok(());
                }
                Some(']') => {
                    let at = self.pos;
                    self.fix(FixKind::MismatchedBracket, at, "]", "}");
                    self.pos += 1;
                    self.out.push('}');
                    return Ok(());
                }
                Some(',') => {
                    self.drop_input(FixKind::ExtraComma, 1);
                    continue;
                }
                Some(_) => {}
            }
            self.key()?;
            let key_end = self.pos;
            let key_end_out = self.out.len();
            self.trivia();
            match self.peek() {
                Some(':') => self.copy(),
                Some('=') => {
                    let at = self.pos;
                    self.fix(FixKind::MissingColon, at, "=", ":");
                    self.pos += 1;
                    self.out.push(':');
                }
                _ => {
                    // Right after the key, before any space.
                    self.fix(FixKind::MissingColon, key_end, "", ":");
                    self.out.insert(key_end_out, ':');
                }
            }
            self.trivia();
            match self.peek() {
                None | Some(',') | Some('}') | Some(']') => self.insert(FixKind::MissingValue, "null"),
                Some(_) => self.value(depth)?,
            }
            if self.after_element('}')? {
                return Ok(());
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<(), Error> {
        if depth > self.max_depth {
            return Err(self.error(ErrorCode::DepthLimit));
        }
        self.copy();
        loop {
            self.trivia();
            match self.peek() {
                None => {
                    self.close_at_end("]");
                    return Ok(());
                }
                Some(']') => {
                    self.copy();
                    return Ok(());
                }
                Some('}') => {
                    let at = self.pos;
                    self.fix(FixKind::MismatchedBracket, at, "}", "]");
                    self.pos += 1;
                    self.out.push(']');
                    return Ok(());
                }
                Some(',') => {
                    self.drop_input(FixKind::ExtraComma, 1);
                    continue;
                }
                Some(_) => {}
            }
            self.value(depth)?;
            if self.after_element(']')? {
                return Ok(());
            }
        }
    }

    /// After an element of a container that `close` ends: consumes a comma
    /// (removing it if it trails), or closes the container. Returns whether
    /// the container is closed.
    fn after_element(&mut self, close: char) -> Result<bool, Error> {
        let other = if close == ']' { '}' } else { ']' };
        let value_end = self.pos;
        let value_end_out = self.out.len();
        self.trivia();
        match self.peek() {
            Some(',') => {
                let comma_at = self.pos;
                let comma_out = self.out.len();
                self.copy();
                self.trivia();
                // Repeated commas.
                while self.peek() == Some(',') {
                    self.drop_input(FixKind::ExtraComma, 1);
                    self.trivia();
                }
                let next = self.peek();
                if next.is_none() || next == Some(close) || next == Some(other) {
                    self.out.remove(comma_out);
                    self.fix(FixKind::TrailingComma, comma_at, ",", "");
                }
                Ok(false)
            }
            None => {
                self.close_at_end(if close == ']' { "]" } else { "}" });
                Ok(true)
            }
            Some(c) => {
                if c == close {
                    self.copy();
                    Ok(true)
                } else if c == other {
                    let at = self.pos;
                    let (from, to) = if close == ']' { ("}", "]") } else { ("]", "}") };
                    self.fix(FixKind::MismatchedBracket, at, from, to);
                    self.pos += 1;
                    self.out.push(close);
                    Ok(true)
                } else {
                    // Right after the element, before any space.
                    self.fix(FixKind::MissingComma, value_end, "", ",");
                    self.out.insert(value_end_out, ',');
                    Ok(false)
                }
            }
        }
    }

    fn key(&mut self) -> Result<(), Error> {
        let c = match self.peek() {
            Some(c) => c,
            None => return Err(self.error(ErrorCode::UnexpectedEnd)),
        };
        match c {
            '"' => self.string(Quote::Double, true),
            '\'' => self.string(Quote::Single, true),
            '\u{201C}' | '\u{201D}' => self.string(Quote::Curly, true),
            _ => {
                if !is_key_char(c) {
                    return Err(self.error(ErrorCode::ExpectedKey));
                }
                let start = self.pos;
                while let Some(k) = self.peek() {
                    if !is_key_char(k) {
                        break;
                    }
                    self.pos += k.len_utf8();
                }
                let word = &self.src[start..self.pos];
                let mut quoted = String::new();
                write_string(&mut quoted, word, false);
                self.fix(FixKind::UnquotedKey, start, word, quoted.as_str());
                self.out.push_str(quoted.as_str());
                Ok(())
            }
        }
    }

    // ----- scalars -----

    fn string(&mut self, quote: Quote, _key: bool) -> Result<(), Error> {
        let start = self.pos;
        let opening = match self.peek() {
            Some(c) => c,
            None => return Ok(()),
        };
        self.pos += opening.len_utf8();
        self.out.push('"');
        match quote {
            Quote::Double => {}
            Quote::Single => self.fix(FixKind::SingleQuotes, start, "'", "\""),
            Quote::Curly => {
                let removed = String::from(opening);
                self.fix(FixKind::SmartQuotes, start, removed.as_str(), "\"");
            }
        }
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => {
                    self.insert(FixKind::UnclosedString, "\"");
                    return Ok(());
                }
            };
            let closes = match quote {
                Quote::Double => c == '"',
                Quote::Single => c == '\'',
                Quote::Curly => c == '\u{201D}' || c == '\u{201C}' || c == '"',
            };
            if closes {
                self.pos += c.len_utf8();
                self.out.push('"');
                return Ok(());
            }
            if c == '\\' {
                self.escape(quote);
            } else if c == '"' {
                // Only inside single or curly quotes.
                self.pos += 1;
                self.out.push_str("\\\"");
            } else if (c as u32) < 0x20 {
                let at = self.pos;
                let mut escaped = String::new();
                write_string(&mut escaped, c.to_string().as_str(), false);
                let inner = String::from(&escaped.as_str()[1..escaped.len() - 1]);
                let removed = String::from(c);
                self.fix(FixKind::ControlCharacter, at, removed.as_str(), inner.as_str());
                self.pos += 1;
                self.out.push_str(inner.as_str());
            } else {
                self.copy();
            }
        }
    }

    /// Handles an escape inside a string, from its backslash.
    fn escape(&mut self, quote: Quote) {
        let at = self.pos;
        let next = self.peek_at(1);
        match next {
            Some('"') | Some('\\') | Some('/') | Some('b') | Some('f') | Some('n') | Some('r') | Some('t') => {
                self.copy();
                self.copy();
            }
            Some('u') => {
                let digits = self.body().get(self.pos + 2..self.pos + 6);
                let valid = match digits {
                    Some(d) => d.bytes().all(|b| b.is_ascii_hexdigit()),
                    None => false,
                };
                if valid {
                    let mut k = 0;
                    while k < 6 {
                        self.copy();
                        k += 1;
                    }
                } else {
                    self.fix(FixKind::InvalidEscape, at, "\\", "\\\\");
                    self.pos += 1;
                    self.out.push_str("\\\\");
                }
            }
            Some('\'') => {
                self.fix(FixKind::InvalidEscape, at, "\\'", "'");
                self.pos += 2;
                self.out.push('\'');
            }
            Some('x') => {
                let digits = self.body().get(self.pos + 2..self.pos + 4);
                let valid = match digits {
                    Some(d) => d.bytes().all(|b| b.is_ascii_hexdigit()),
                    None => false,
                };
                if valid {
                    let hex = match digits {
                        Some(d) => String::from(d),
                        None => String::new(),
                    };
                    let removed = format!("\\x{hex}");
                    let inserted = format!("\\u00{hex}");
                    self.fix(FixKind::InvalidEscape, at, removed.as_str(), inserted.as_str());
                    self.pos += 4;
                    self.out.push_str(inserted.as_str());
                } else {
                    self.fix(FixKind::InvalidEscape, at, "\\", "\\\\");
                    self.pos += 1;
                    self.out.push_str("\\\\");
                }
            }
            None => {
                // A backslash at the very end: keep it as a character.
                self.fix(FixKind::InvalidEscape, at, "\\", "\\\\");
                self.pos += 1;
                self.out.push_str("\\\\");
            }
            Some(_) => {
                // An escape JSON doesn't have, such as \d in a regular
                // expression or \U in a Windows path: keep the backslash.
                let _ = quote;
                self.fix(FixKind::InvalidEscape, at, "\\", "\\\\");
                self.pos += 1;
                self.out.push_str("\\\\");
            }
        }
    }

    fn number(&mut self) -> Result<(), Error> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            let sign_after_exponent = (c == '+' || c == '-') && self.pos > start && {
                let before = self.src.as_bytes()[self.pos - 1];
                before == b'e' || before == b'E'
            };
            let leading_sign = (c == '+' || c == '-') && self.pos == start;
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || sign_after_exponent || leading_sign {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let raw = &self.src[start..self.pos];
        if crate::number::is_valid(raw.as_bytes()) {
            self.out.push_str(raw);
            return Ok(());
        }
        match normalize_number(raw) {
            Some((text, kind)) => {
                self.fix(kind, start, raw, text.as_str());
                self.out.push_str(text.as_str());
                Ok(())
            }
            None => {
                self.pos = start;
                Err(self.error(ErrorCode::InvalidNumber))
            }
        }
    }

    fn word(&mut self) -> Result<(), Error> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if !is_word_char(c) {
                break;
            }
            self.pos += c.len_utf8();
        }
        let word = &self.src[start..self.pos];
        if LITERALS.contains(&word) {
            self.out.push_str(word);
            return Ok(());
        }
        let respelled = match word {
            "True" | "TRUE" => Some(("true", FixKind::PythonLiteral)),
            "False" | "FALSE" => Some(("false", FixKind::PythonLiteral)),
            "None" | "NULL" | "Null" | "nil" => Some(("null", FixKind::PythonLiteral)),
            "undefined" => Some(("null", FixKind::Undefined)),
            "NaN" | "Infinity" | "inf" | "nan" => Some(("null", FixKind::NonFiniteNumber)),
            _ => None,
        };
        if let Some((text, kind)) = respelled {
            self.fix(kind, start, word, text);
            self.out.push_str(text);
            return Ok(());
        }
        // `tru`, `fals`, `nul` cut off by the end of the input.
        if self.pos >= self.end {
            for literal in LITERALS {
                if literal.starts_with(word) {
                    self.fix(FixKind::TruncatedLiteral, start, word, literal);
                    self.out.push_str(literal);
                    return Ok(());
                }
            }
        }
        // A bare word: take it, with any spaces inside, up to the next
        // delimiter.
        let mut end = self.pos;
        let mut scan = self.pos;
        while let Some(c) = self.body()[scan..].chars().next() {
            if c == ',' || c == '}' || c == ']' || c == ':' || c == '\n' || c == '\r' || c == '"' {
                break;
            }
            scan += c.len_utf8();
            if !c.is_whitespace() {
                end = scan;
            }
        }
        self.pos = end;
        let text = &self.src[start..end];
        let mut quoted = String::new();
        write_string(&mut quoted, text, false);
        self.fix(FixKind::UnquotedString, start, text, quoted.as_str());
        self.out.push_str(quoted.as_str());
        Ok(())
    }
}

/// Respells a number-like token in JSON's grammar, if it can.
fn normalize_number(raw: &str) -> Option<(String, FixKind)> {
    let cleaned: String = raw.chars().filter(|c| *c != '_').collect();
    let mut text = cleaned.as_str();
    let mut negative = false;
    if let Some(rest) = text.strip_prefix('+') {
        text = rest;
    } else if let Some(rest) = text.strip_prefix('-') {
        negative = true;
        text = rest;
    }
    let lower = text.to_ascii_lowercase();
    if lower == "infinity" || lower == "inf" || lower == "nan" {
        return Some((String::from("null"), FixKind::NonFiniteNumber));
    }
    let sign = if negative { "-" } else { "" };
    if lower.starts_with("0x") {
        let digits = &lower.as_str()[2..];
        if digits.is_empty() {
            return None;
        }
        let value = u128::from_str_radix(digits, 16).ok()?;
        return Some((format!("{sign}{value}"), FixKind::NumberFormat));
    }
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(i) => (&text[..i], Some(&text[i + 1..])),
        None => (text, None),
    };
    let (integer, fraction) = match mantissa.find('.') {
        Some(i) => (&mantissa[..i], &mantissa[i + 1..]),
        None => (mantissa, ""),
    };
    if !integer.bytes().all(|b| b.is_ascii_digit()) || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if integer.is_empty() && fraction.is_empty() {
        return None;
    }
    let trimmed = integer.trim_start_matches('0');
    let mut out = String::from(sign);
    out.push_str(if trimmed.is_empty() { "0" } else { trimmed });
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    if let Some(e) = exponent {
        let (e_sign, e_digits) = if let Some(rest) = e.strip_prefix('-') {
            ("-", rest)
        } else if let Some(rest) = e.strip_prefix('+') {
            ("+", rest)
        } else {
            ("", e)
        };
        if !e_digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        // An exponent with no digits was cut off; leave it out.
        if !e_digits.is_empty() {
            out.push('e');
            out.push_str(e_sign);
            out.push_str(e_digits);
        }
    }
    if crate::number::is_valid(out.as_bytes()) { Some((out, FixKind::NumberFormat)) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(text: &str) -> String {
        match repair(text) {
            Ok(r) => r.text,
            Err(e) => panic!("{text:?} should repair: {e}"),
        }
    }

    fn kinds(text: &str) -> Vec<FixKind> {
        repair(text).unwrap().fixes.iter().map(|f| f.kind).collect()
    }

    #[test]
    fn valid_json_is_left_alone() {
        for text in [
            "{}",
            "  [1, 2.5e-3, -0, \"a\\n\\u00e9\\ud800\", true, false, null]  \n",
            "{\"a\": {\"b\": [[], {}]}, \"a\": 2}",
            "\"\u{1F600}\"",
        ] {
            let r = repair(text).unwrap();
            assert_eq!(r.text, text);
            assert!(!r.changed(), "{text:?}: {:?}", r.fixes);
        }
    }

    #[test]
    fn commas() {
        assert_eq!(fixed("[1, 2, ]"), "[1, 2 ]");
        assert_eq!(fixed("{\"a\": 1,}"), "{\"a\": 1}");
        assert_eq!(fixed("[1,,2]"), "[1,2]");
        assert_eq!(fixed("[,1]"), "[1]");
        assert_eq!(fixed("[1 2]"), "[1, 2]");
        assert_eq!(fixed("{\"a\": 1\n\"b\": 2}"), "{\"a\": 1,\n\"b\": 2}");
        assert_eq!(kinds("[1,,]"), [FixKind::TrailingComma, FixKind::ExtraComma]);
    }

    #[test]
    fn comments() {
        assert_eq!(fixed("// head\n{\"a\": /* inline */ 1 # tail\n}"), "\n{\"a\":  1 \n}");
        assert_eq!(fixed("[1 /* never closed"), "[1] ");
        assert_eq!(fixed("[1] // done\r\n"), "[1] \r\n");
    }

    #[test]
    fn quotes_and_keys() {
        assert_eq!(fixed("{'a': 'it\\'s \"x\"'}"), "{\"a\": \"it's \\\"x\\\"\"}");
        assert_eq!(fixed("{\u{201C}a\u{201D}: \u{201C}b\u{201D}}"), "{\"a\": \"b\"}");
        assert_eq!(fixed("{a: 1, b-c.d: 2, $e_f: 3}"), "{\"a\": 1, \"b-c.d\": 2, \"$e_f\": 3}");
        assert_eq!(fixed("{\"a\" 1, \"b\" = 2}"), "{\"a\": 1, \"b\" : 2}");
    }

    #[test]
    fn words() {
        assert_eq!(
            fixed("[True, False, None, undefined, NaN, -Infinity, Infinity]"),
            "[true, false, null, null, null, null, null]"
        );
        assert_eq!(fixed("{status: in progress, ok: yes}"), "{\"status\": \"in progress\", \"ok\": \"yes\"}");
    }

    #[test]
    fn numbers() {
        assert_eq!(
            fixed("[+1, 01, .5, -.5, 5., 0x1F, -0xff, 1_000, 1e, 1.5E+, 00.25]"),
            "[1, 1, 0.5, -0.5, 5, 31, -255, 1000, 1, 1.5, 0.25]"
        );
        assert_eq!(repair("[1.2.3]").unwrap_err().code(), ErrorCode::InvalidNumber);
        assert_eq!(repair("[0xZZ]").unwrap_err().code(), ErrorCode::InvalidNumber);
    }

    #[test]
    fn strings() {
        assert_eq!(fixed("[\"a\tb\nc\"]"), "[\"a\\tb\\nc\"]");
        assert_eq!(fixed("[\"\\d+ \\x41 C:\\Users\"]"), "[\"\\\\d+ \\u0041 C:\\\\Users\"]");
        assert_eq!(fixed("[\"\\u12\"]"), "[\"\\\\u12\"]");
    }

    #[test]
    fn truncated_input() {
        assert_eq!(fixed("{\"a\": [1, 2"), "{\"a\": [1, 2]}");
        assert_eq!(fixed("{\"a\": \"hel"), "{\"a\": \"hel\"}");
        assert_eq!(fixed("{\"a\": tr"), "{\"a\": true}");
        assert_eq!(fixed("[nul"), "[null]");
        assert_eq!(fixed("{\"a\":"), "{\"a\":null}");
        assert_eq!(fixed("{\"a\""), "{\"a\":null}");
        assert_eq!(fixed("[1,"), "[1]");
        assert_eq!(fixed("[\"a\\"), "[\"a\\\\\"]");
        assert_eq!(kinds("{\"a\": [1"), [FixKind::UnclosedContainer, FixKind::UnclosedContainer]);
    }

    #[test]
    fn brackets() {
        assert_eq!(fixed("[1, 2}"), "[1, 2]");
        assert_eq!(fixed("{\"a\": 1]"), "{\"a\": 1}");
        assert_eq!(fixed("[1]]"), "[1]");
        assert_eq!(fixed("{\"a\": 1}}\n"), "{\"a\": 1}\n");
    }

    #[test]
    fn wrappers() {
        assert_eq!(fixed("```json\n{\"a\": 1}\n```\n"), "{\"a\": 1}\n");
        assert_eq!(fixed("```json\n{\"a\": [1, 2\n```"), "{\"a\": [1, 2]}\n");
        // A leading byte order mark is valid JSON and stays; others go.
        // (Found by the repair fuzz target.)
        assert_eq!(fixed("\u{feff}{}"), "\u{feff}{}");
        assert!(kinds("\u{feff}{}").is_empty());
        assert_eq!(fixed("\u{feff}[1,]"), "\u{feff}[1]");
        assert_eq!(fixed("\u{feff}```json\n[1]\n```"), "\u{feff}[1]\n");
        assert_eq!(fixed("[\u{feff}1]"), "[1]");
        assert_eq!(kinds("[\u{feff}1]"), [FixKind::ByteOrderMark]);
        assert_eq!(fixed("[1,\u{a0}2]"), "[1, 2]");
    }

    #[test]
    fn unfixable() {
        assert_eq!(repair("").unwrap_err().code(), ErrorCode::EmptyInput);
        assert_eq!(repair("  // nothing\n").unwrap_err().code(), ErrorCode::EmptyInput);
        assert_eq!(repair("[1] [2]").unwrap_err().code(), ErrorCode::TrailingContent);
        assert_eq!(repair("{:}").unwrap_err().code(), ErrorCode::ExpectedKey);
        assert_eq!(repair("[@]").unwrap_err().code(), ErrorCode::ExpectedValue);
        let deep = "[".repeat(5000);
        assert_eq!(repair(deep.as_str()).unwrap_err().code(), ErrorCode::DepthLimit);
    }

    #[test]
    fn bytes_must_be_utf8() {
        let e = repair_bytes(b"[1,\n \"\xFF\"]", &Limits::default()).unwrap_err();
        assert_eq!((e.code(), e.line(), e.column()), (ErrorCode::InvalidUtf8, 2, 3));
        assert_eq!(repair_bytes(b"[1,]", &Limits::default()).unwrap().text, "[1]");
    }

    #[test]
    fn fix_positions() {
        let r = repair("{\n  'é': 1,\n}").unwrap();
        let summary: Vec<(FixKind, usize, usize)> =
            r.fixes.iter().map(|f| (f.kind, f.position.line, f.position.column)).collect();
        assert_eq!(summary, [(FixKind::SingleQuotes, 2, 3), (FixKind::TrailingComma, 2, 9)]);
        assert!(r.fixes[1].description().starts_with("removed a trailing comma"));
    }
}
