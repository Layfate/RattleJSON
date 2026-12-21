#![no_main]
use libfuzzer_sys::fuzz_target;
use rattlejson::Number;

// Number conversions never panic, equality is by value, and a finite double
// survives a trip through its JavaScript spelling.
fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else { return };
    let parsed = Number::parse(text);
    // Without surrounding whitespace, the grammar and the parser agree.
    let bare = !text.starts_with('\u{feff}') && text.trim_matches([' ', '\t', '\r', '\n']) == text;
    if bare {
        assert_eq!(parsed.is_some(), rattlejson::parse(text).map(|v| v.as_number().is_some()).unwrap_or(false));
    }
    if let Some(n) = parsed {
        assert_eq!(n, n.clone());
        let _ = (n.as_i64(), n.as_u64(), n.as_i128(), n.as_u128(), n.is_integer(), n.is_negative());
        let x = n.as_f64();
        if x.is_finite() {
            let back = Number::from_f64(x).expect("finite");
            assert_eq!(back.as_f64(), x);
        }
        if let Some(i) = n.as_i64() {
            assert_eq!(Number::from(i), n);
        }
    }
});
