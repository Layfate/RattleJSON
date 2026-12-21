#![no_main]
use libfuzzer_sys::fuzz_target;
use rattlejson::repair::repair;
use rattlejson::{Options, parse_with};

// Repair never panics; what it returns is valid and needs no more repair; and
// valid JSON comes back unchanged.
fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let Ok(repaired) = repair(text) else { return };
    let again = repair(repaired.text.as_str()).expect("repaired text repairs");
    assert!(again.fixes.is_empty(), "repair is not idempotent: {:?}", again.fixes);
    if parse_with(data, &Options::default()).is_ok() {
        assert_eq!(repaired.text, text);
        assert!(repaired.fixes.is_empty());
    }
});
