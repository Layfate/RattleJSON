//! The public conformance suites, vendored under tests/data:
//!
//! - JSONTestSuite (RFC 8259 parsing), https://github.com/nst/JSONTestSuite
//! - json-patch-tests (RFC 6902), https://github.com/json-patch/json-patch-tests
//! - json-canonicalization's test data (RFC 8785), https://github.com/cyberphone/json-canonicalization

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use rattlejson::canonical::canonicalize;
use rattlejson::patch::Patch;
use rattlejson::{ErrorCode, Options, Value, parse, parse_with, to_string};

fn data(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("data").join(path)
}

fn files(dir: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(data(dir)).expect("test data folder") {
        let path = entry.expect("entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        out.push((name, fs::read(&path).expect("readable file")));
    }
    out.sort();
    out
}

/// Hands out one byte per read, so that every token is split across reads.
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

/// Parses through the streaming reader, one byte per read.
fn parse_trickled(bytes: &[u8]) -> rattlejson::Result<Value> {
    rattlejson::parse_reader(Trickle(bytes), &Options::default())
}

/// The implementation-defined (i_) cases that RattleJSON accepts: numbers
/// of any size (kept losslessly), 500 levels of nesting (the default limit is
/// 512) and a UTF-8 byte order mark. Every other i_ case is refused: invalid
/// UTF-8, lone surrogates and UTF-16 or UTF-32 input. A change here is a change in behaviour, so it
/// must be deliberate (and noted in COMPATIBILITY.md).
const ACCEPTED_I: [&str; 12] = [
    "i_number_double_huge_neg_exp.json",
    "i_number_huge_exp.json",
    "i_number_neg_int_huge_exp.json",
    "i_number_pos_double_huge_exp.json",
    "i_number_real_neg_overflow.json",
    "i_number_real_pos_overflow.json",
    "i_number_real_underflow.json",
    "i_number_too_big_neg_int.json",
    "i_number_too_big_pos_int.json",
    "i_number_very_big_negative_int.json",
    "i_structure_500_nested_arrays.json",
    "i_structure_UTF-8_BOM_empty_object.json",
];

#[test]
fn json_test_suite() {
    let cases = files("JSONTestSuite/test_parsing");
    assert_eq!(cases.len(), 318, "the whole suite is vendored");
    let mut accepted_i = Vec::new();
    let mut failures = Vec::new();
    for (name, bytes) in &cases {
        let whole = parse_with(bytes, &Options::default());
        let trickled = parse_trickled(bytes);
        // The streaming path must agree exactly, errors included.
        match (&whole, &trickled) {
            (Ok(a), Ok(b)) => {
                if to_string(a) != to_string(b) {
                    failures.push(format!("{name}: streaming gave another value"));
                }
            }
            (Err(a), Err(b)) => {
                if (a.code(), a.position()) != (b.code(), b.position()) {
                    failures.push(format!("{name}: streaming gave {b:?}, slice gave {a:?}"));
                }
            }
            _ => failures.push(format!("{name}: streaming and slice parsing disagree")),
        }
        if name.starts_with("y_") {
            match &whole {
                Ok(v) => {
                    // Whatever parses, writes back to the same value.
                    let again = parse(to_string(v).as_str());
                    if again.as_ref().map(to_string).ok() != Some(to_string(v)) {
                        failures.push(format!("{name}: no round trip"));
                    }
                }
                Err(e) => failures.push(format!("{name}: must be accepted, got {e}")),
            }
        } else if name.starts_with("n_") {
            if whole.is_ok() {
                failures.push(format!("{name}: must be refused"));
            }
        } else if whole.is_ok() {
            accepted_i.push(name.clone());
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(accepted_i, ACCEPTED_I, "implementation-defined cases changed");
}

#[test]
fn deep_nesting_is_a_clean_error() {
    let (_, bytes) = files("JSONTestSuite/test_parsing")
        .into_iter()
        .find(|(n, _)| n == "n_structure_100000_opening_arrays.json")
        .expect("case present");
    assert_eq!(parse_with(&bytes, &Options::default()).unwrap_err().code(), ErrorCode::DepthLimit);
    let unlimited = Options::default().with_limits(rattlejson::Limits::none());
    assert_eq!(parse_with(&bytes, &unlimited).unwrap_err().code(), ErrorCode::UnexpectedEnd);
}

#[test]
fn lossless_numbers_from_the_suite() {
    let v = parse_with(b"[123123123123123123123123123123]", &Options::default()).unwrap();
    assert_eq!(to_string(&v), "[123123123123123123123123123123]");
    let v = parse_with(b"[100000000000000000000.000000000000000000001]", &Options::default()).unwrap();
    assert_eq!(to_string(&v), "[100000000000000000000.000000000000000000001]");
}

fn patch_suite(file: &str) -> (usize, Vec<String>) {
    let text = fs::read_to_string(data(file)).expect("suite file");
    let tests = parse(text.as_str()).expect("suite parses");
    let mut ran = 0;
    let mut failures = Vec::new();
    for (i, test) in tests.as_array().expect("an array").iter().enumerate() {
        if test.get("disabled").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        ran += 1;
        let label = test.get("comment").and_then(Value::as_str).map(String::from).unwrap_or(format!("#{i}"));
        let mut doc = test.get("doc").cloned().unwrap_or_default();
        let before = doc.clone();
        let patch = test.get("patch").cloned().unwrap_or_default();
        let result = Patch::from_value(&patch).and_then(|p| p.apply(&mut doc));
        match (test.get("expected"), test.get("error")) {
            (_, Some(_)) => {
                if result.is_ok() {
                    failures.push(format!("{label}: should fail"));
                } else if doc != before {
                    failures.push(format!("{label}: failed but changed the document"));
                }
            }
            (Some(expected), None) => match result {
                Ok(()) => {
                    if &doc != expected {
                        failures.push(format!("{label}: got {doc}, expected {expected}"));
                    }
                }
                Err(e) => failures.push(format!("{label}: {e}")),
            },
            (None, None) => {
                if let Err(e) = result {
                    failures.push(format!("{label}: {e}"));
                }
            }
        }
    }
    (ran, failures)
}

#[test]
fn json_patch_tests() {
    let (ran, failures) = patch_suite("json-patch-tests/tests.json");
    assert!(ran > 90, "ran {ran}");
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn json_patch_spec_examples() {
    let (ran, failures) = patch_suite("json-patch-tests/spec_tests.json");
    assert!(ran > 15, "ran {ran}");
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn json_canonicalization() {
    let inputs = files("json-canonicalization/input");
    assert_eq!(inputs.len(), 6);
    for (name, input) in inputs {
        let expected = fs::read(data("json-canonicalization/output").join(name.as_str())).expect("output file");
        let got = canonicalize(&input).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(got.as_bytes(), expected.as_slice(), "{name}");
    }
}

#[test]
fn surrogate_cases_pass_when_replaced() {
    let replace = Options::default().with_lone_surrogates(rattlejson::LoneSurrogates::Replace);
    let names = [
        "i_object_key_lone_2nd_surrogate.json",
        "i_string_1st_surrogate_but_2nd_missing.json",
        "i_string_1st_valid_surrogate_2nd_invalid.json",
        "i_string_incomplete_surrogate_and_escape_valid.json",
        "i_string_incomplete_surrogate_pair.json",
        "i_string_incomplete_surrogates_escape_valid.json",
        "i_string_invalid_lonely_surrogate.json",
        "i_string_invalid_surrogate.json",
        "i_string_inverted_surrogates_U+1D11E.json",
        "i_string_lone_second_surrogate.json",
    ];
    for name in names {
        let bytes = fs::read(data("JSONTestSuite/test_parsing").join(name)).expect("case present");
        assert_eq!(parse_with(&bytes, &Options::default()).unwrap_err().code(), ErrorCode::LoneSurrogate, "{name}");
        let value = parse_with(&bytes, &replace).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(to_string(&value).contains('\u{FFFD}'), "{name}");
    }
}

#[test]
fn repair_leaves_every_accepted_case_alone() {
    let mut checked = 0;
    for entry in fs::read_dir(data("JSONTestSuite/test_parsing")).expect("suite present") {
        let path = entry.expect("readable").path();
        let bytes = fs::read(&path).expect("readable");
        if parse_with(&bytes, &Options::default()).is_err() {
            continue;
        }
        let repaired = rattlejson::repair::repair_bytes(&bytes, &rattlejson::Limits::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(repaired.text.as_bytes(), &bytes[..], "{}", path.display());
        assert!(repaired.fixes.is_empty(), "{}: {:?}", path.display(), repaired.fixes);
        checked += 1;
    }
    assert_eq!(checked, 95 + 12);
}
