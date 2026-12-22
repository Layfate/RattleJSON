//! The documented differences. All are texts that RattleJSON reads and a peer
//! refuses, and each counts only if the text has what the peer refuses.

use rattlejson::{Event, Number, Reader};

use crate::Peer;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Known {
    ByteOrderMark,
    Depth,
    PastDouble,
    PastInteger,
}

impl Known {
    pub fn describe(self) -> &'static str {
        match self {
            Known::ByteOrderMark => "it refuses a byte order mark, which RFC 8259 lets a parser ignore",
            Known::Depth => "it refuses 128 levels of nesting or more, where RattleJSON's limit is 512",
            Known::PastDouble => "it refuses a number past a double's range, whose digits RattleJSON keeps",
            Known::PastInteger => "it refuses a whole number past 64 bits, whose digits RattleJSON keeps",
        }
    }
}

/// Why `peer` refuses `data`, which RattleJSON accepts.
pub(crate) fn explain(data: &[u8], peer: Peer) -> Option<Known> {
    if data.starts_with(b"\xEF\xBB\xBF") {
        return Some(Known::ByteOrderMark);
    }
    // From the text, not its value, which lacks what a repeated key replaced.
    let (mut depth, mut deepest, mut past_double, mut past_integer) = (0usize, 0usize, false, false);
    let mut reader = Reader::new(data);
    while let Ok(Some(event)) = reader.next_event() {
        match event {
            Event::Number(n) => {
                past_double |= n.as_f64().is_infinite();
                past_integer |= is_past_64_bits(&n);
            }
            Event::BeginArray | Event::BeginObject => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            Event::EndArray | Event::EndObject => depth -= 1,
            _ => {}
        }
    }
    if peer != Peer::SimdJson && deepest >= 128 {
        Some(Known::Depth)
    } else if past_double {
        Some(Known::PastDouble)
    } else if peer == Peer::SimdJson && past_integer {
        Some(Known::PastInteger)
    } else {
        None
    }
}

fn is_past_64_bits(n: &Number) -> bool {
    let whole = !n.as_str().contains(['.', 'e', 'E']);
    whole && n.as_i64().is_none() && n.as_u64().is_none()
}
