//! Parsing options and resource limits.

/// Caps that keep hostile input from exhausting memory or the stack. Every
/// parser and the [`Reader`](crate::Reader) enforce them, and exceeding one
/// is an error with its own code, never a crash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Limits {
    /// How deeply arrays and objects may nest. The top-level value is at
    /// depth 1 if it is an array or object.
    pub max_depth: usize,
    /// The most bytes one decoded string (or key) may hold.
    pub max_string_bytes: usize,
    /// The most characters one number may have.
    pub max_number_chars: usize,
    /// The most bytes of input that may be read in all.
    pub max_input_bytes: usize,
}

impl Limits {
    /// Limits for input from people or systems you don't trust: depth 64,
    /// strings up to 1 MiB, numbers up to 100 characters, 16 MiB of input.
    pub const fn untrusted() -> Limits {
        Limits { max_depth: 64, max_string_bytes: 1 << 20, max_number_chars: 100, max_input_bytes: 16 << 20 }
    }

    /// No limits beyond the machine's. Deep nesting stays safe, since no
    /// part of RattleJSON recurses on the input's depth when parsing, but
    /// memory may run out.
    pub const fn none() -> Limits {
        Limits {
            max_depth: usize::MAX,
            max_string_bytes: usize::MAX,
            max_number_chars: usize::MAX,
            max_input_bytes: usize::MAX,
        }
    }
}

impl Default for Limits {
    /// Depth 512, strings up to 256 MiB, numbers up to 4,096 characters, and
    /// any size of input.
    fn default() -> Limits {
        Limits { max_depth: 512, max_string_bytes: 256 << 20, max_number_chars: 4096, max_input_bytes: usize::MAX }
    }
}

/// What to do when an object has the same key twice. RFC 8259 says keys
/// SHOULD be unique but leaves the rest to each implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DuplicateKeys {
    /// Refuse the input with [`ErrorCode::DuplicateKey`](crate::ErrorCode::DuplicateKey).
    Error,
    /// Keep the first value.
    First,
    /// Keep the last value, in the place of the first key, as JavaScript's
    /// `JSON.parse` does.
    #[default]
    Last,
    /// Keep every member, in order. Lookups find the first.
    Keep,
}

/// What to do with a `\u` escape of half a surrogate pair, such as
/// `"\uD800"`. Such a string can't be held in UTF-8, so it can't be kept
/// as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LoneSurrogates {
    /// Refuse the input with [`ErrorCode::LoneSurrogate`](crate::ErrorCode::LoneSurrogate).
    #[default]
    Error,
    /// Put U+FFFD REPLACEMENT CHARACTER in its place.
    Replace,
}

/// How to parse.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Options {
    /// Resource limits.
    pub limits: Limits,
    /// What to do with a repeated key.
    pub duplicate_keys: DuplicateKeys,
    /// What to do with half a surrogate pair.
    pub lone_surrogates: LoneSurrogates,
    /// Read a stream of values, such as JSON Lines or concatenated JSON,
    /// rather than exactly one. Only [`Reader`](crate::Reader) and
    /// [`validate`](crate::validate) use this.
    pub multiple_values: bool,
}

impl Options {
    /// Refuses repeated keys and lone surrogates, with the default limits.
    pub fn strict() -> Options {
        Options { duplicate_keys: DuplicateKeys::Error, lone_surrogates: LoneSurrogates::Error, ..Options::default() }
    }

    /// Strict, with [`Limits::untrusted`].
    pub fn untrusted() -> Options {
        Options { limits: Limits::untrusted(), ..Options::strict() }
    }

    /// The same options with other limits.
    pub fn with_limits(mut self, limits: Limits) -> Options {
        self.limits = limits;
        self
    }

    /// The same options with another rule for repeated keys.
    pub fn with_duplicate_keys(mut self, rule: DuplicateKeys) -> Options {
        self.duplicate_keys = rule;
        self
    }

    /// The same options with another rule for lone surrogates.
    pub fn with_lone_surrogates(mut self, rule: LoneSurrogates) -> Options {
        self.lone_surrogates = rule;
        self
    }

    /// The same options, reading many values or exactly one.
    pub fn with_multiple_values(mut self, multiple: bool) -> Options {
        self.multiple_values = multiple;
        self
    }
}
