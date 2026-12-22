//! Whether RattleJSON and other parsers agree on an input.
//!
//! They must accept the same texts and read the same values. Where a peer is
//! known to differ, [`Known`] says how. Any other is a [`Disagreement`],
//! and a bug in one of the two.

use std::collections::BTreeMap;

use rattlejson::{Options, Value};
use serde_json::Value as Common;

mod known;

pub use known::Known;

/// The parsers to compare with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Peer {
    SerdeJson,
    SimdJson,
    SonicRs,
}

impl Peer {
    pub const ALL: [Peer; 3] = [Peer::SerdeJson, Peer::SimdJson, Peer::SonicRs];

    pub fn name(self) -> &'static str {
        match self {
            Peer::SerdeJson => "serde_json",
            Peer::SimdJson => "simd-json",
            Peer::SonicRs => "sonic-rs",
        }
    }

    /// Parses with the peer. All of them can fill serde_json's `Value`.
    fn parse(self, data: &[u8]) -> Result<Common, String> {
        match self {
            Peer::SerdeJson => serde_json::from_slice(data).map_err(|e| e.to_string()),
            // It unescapes in place, so it needs a copy.
            Peer::SimdJson => simd_json::serde::from_slice(&mut data.to_vec()).map_err(|e| e.to_string()),
            Peer::SonicRs => sonic_rs::from_slice(data).map_err(|e| e.to_string()),
        }
    }
}

/// How a comparison went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Agreement {
    /// Both read the same value.
    Accepted,
    /// Both refused the text.
    Rejected,
    /// They differ in a documented way.
    Differs(Known),
}

/// A difference that nothing documented explains.
#[derive(Clone, Debug)]
pub struct Disagreement {
    pub peer: Peer,
    pub ours: String,
    pub theirs: String,
}

/// Compares the parsers on one input.
pub fn check(data: &[u8], peer: Peer) -> Result<Agreement, Disagreement> {
    let ours = rattlejson::parse_with(data, &Options::default());
    let theirs = peer.parse(data);
    match (&ours, &theirs) {
        (Ok(a), Ok(b)) if same(a, b) => return Ok(Agreement::Accepted),
        (Err(_), Err(_)) => return Ok(Agreement::Rejected),
        (Ok(_), Err(_)) => {
            if let Some(known) = known::explain(data, peer) {
                return Ok(Agreement::Differs(known));
            }
        }
        _ => {}
    }
    Err(Disagreement {
        peer,
        ours: ours.map_or_else(|e| format!("error: {e}"), |v| rattlejson::to_string(&v)),
        theirs: theirs.map_or_else(|e| format!("error: {e}"), |v| v.to_string()),
    })
}

/// Whether two values are the same, with numbers as 64-bit integers if they
/// are, and as the nearest doubles if not. Members may be in any order.
fn same(ours: &Value, theirs: &Common) -> bool {
    match (ours, theirs) {
        (Value::Null, Common::Null) => true,
        (Value::Bool(a), Common::Bool(b)) => a == b,
        (Value::String(a), Common::String(b)) => a == b,
        (Value::Number(a), Common::Number(b)) => {
            let integers = match (a.as_i64(), a.as_u64()) {
                (Some(n), _) if b.is_i64() => Some(n) == b.as_i64(),
                (_, Some(n)) if b.is_u64() => Some(n) == b.as_u64(),
                _ => true,
            };
            // `==`, because some peers read -0 as the integer 0.
            integers && Some(a.as_f64()) == b.as_f64()
        }
        (Value::Array(a), Common::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Common::Object(b)) => {
            let a: BTreeMap<&str, &Value> = a.iter().map(|(key, value)| (key.as_str(), value)).collect();
            a.len() == b.len() && a.iter().all(|(key, a)| b.get(*key).is_some_and(|b| same(a, b)))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_documented_causes_are_known() {
        for peer in Peer::ALL {
            assert_eq!(check(b"[1.5, -0, 18446744073709551615]", peer).unwrap(), Agreement::Accepted);
            assert_eq!(check(b"[1,]", peer).unwrap(), Agreement::Rejected);
            assert_eq!(check(b"1e999", peer).unwrap(), Agreement::Differs(Known::PastDouble));
            assert_eq!(check(b"\xEF\xBB\xBF1", peer).unwrap(), Agreement::Differs(Known::ByteOrderMark));
        }
        let one = rattlejson::parse("[1]").unwrap();
        assert_eq!(known::explain(b"[1]", Peer::SimdJson), None);
        assert_eq!(known::explain(b"[1.0]", Peer::SerdeJson), None);
        assert!(!same(&one, &serde_json::from_str("[2]").unwrap()));
        assert!(!same(&one, &serde_json::from_str("[1,1]").unwrap()));
        assert!(!same(&rattlejson::parse("9007199254740993").unwrap(), &Common::from(9007199254740992u64)));
    }
}
