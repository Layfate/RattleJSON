#![no_main]
use libfuzzer_sys::fuzz_target;
use rattlejson::patch::Patch;
use rattlejson::{Pointer, parse_with};

// The input is a document and a patch, separated by a zero byte. Applying a
// patch never panics, and a failed patch leaves the document as it was.
fuzz_target!(|data: &[u8]| {
    let Some(split) = data.iter().position(|b| *b == 0) else { return };
    let options = rattlejson::Options::default();
    let Ok(doc) = parse_with(&data[..split], &options) else { return };
    let Ok(patch_value) = parse_with(&data[split + 1..], &options) else { return };
    if let Ok(patch) = Patch::from_value(&patch_value) {
        let mut work = doc.clone();
        if patch.apply(&mut work).is_err() {
            assert_eq!(work, doc);
        }
        // A patch writes back to an equal patch.
        assert_eq!(Patch::from_value(&patch.to_value()).ok(), Some(patch));
    }
    // Every pointer-shaped string in the patch parses and prints back.
    if let Some(items) = patch_value.as_array() {
        for item in items {
            if let Some(path) = item.get("path").and_then(|p| p.as_str()) {
                if let Ok(p) = Pointer::parse(path) {
                    assert_eq!(p.to_string(), path);
                    let _ = p.get(&doc);
                }
            }
        }
    }
});
