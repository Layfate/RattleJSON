#![no_main]
use libfuzzer_sys::fuzz_target;
use rattlejson::canonical::{canonicalize, is_canonical};

// Canonical output is canonical, and canonicalizing it again changes nothing.
fuzz_target!(|data: &[u8]| {
    if let Ok(canonical) = canonicalize(data) {
        assert!(is_canonical(canonical.as_bytes()));
        assert_eq!(canonicalize(canonical.as_bytes()).ok().as_deref(), Some(canonical.as_str()));
    }
});
