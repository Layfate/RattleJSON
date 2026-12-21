//! Property tests with a fixed seed, so every run checks the same cases and a
//! failure can be reproduced. They use no crates: Rattle has no registry, and
//! the tests should build wherever the library does. Coverage-guided fuzzing
//! of the same properties lives in fuzz/.

// Nested `if let`s instead of let chains, which Rust 1.88 lacks.
#![allow(clippy::collapsible_if)]

use std::io::Read;

use rattlejson::canonical::{canonicalize, is_canonical, to_canonical_string};
use rattlejson::patch::{Operation, Patch, diff};
use rattlejson::repair::repair;
use rattlejson::{Number, Object, Options, Pointer, Value, parse, parse_with, to_string, to_string_pretty};

/// xorshift64*: small, fast and good enough to pick test cases.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % (n as u64)) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const CHARS: [char; 14] =
    ['a', 'b', 'Z', ' ', '"', '\\', '/', '\n', '\u{1}', '\u{7f}', 'é', '😀', '\u{2028}', '\u{FFFF}'];

fn random_string(rng: &mut Rng) -> String {
    let length = rng.below(6);
    (0..length).map(|_| *rng.pick(&CHARS)).collect()
}

fn random_number(rng: &mut Rng) -> Number {
    let mut text = String::new();
    if rng.below(3) == 0 {
        text.push('-');
    }
    match rng.below(4) {
        0 => text.push('0'),
        1 => text.push_str(rng.below(1000).to_string().as_str()),
        2 => text.push_str("123456789012345678901234567890"),
        _ => text.push_str(rng.next().to_string().as_str()),
    }
    if rng.below(3) == 0 {
        text.push('.');
        text.push_str(rng.below(100_000).to_string().as_str());
    }
    if rng.below(4) == 0 {
        text.push(*rng.pick(&['e', 'E']));
        let sign: &&str = rng.pick(&["", "+", "-"]);
        text.push_str(sign);
        text.push_str(rng.below(400).to_string().as_str());
    }
    Number::parse(text.as_str()).expect("generated numbers are valid")
}

fn random_value(rng: &mut Rng, depth: usize) -> Value {
    let choice = if depth == 0 { rng.below(5) } else { rng.below(7) };
    match choice {
        0 => Value::Null,
        1 => Value::Bool(rng.below(2) == 0),
        2 => Value::Number(random_number(rng)),
        3 | 4 => Value::String(random_string(rng)),
        5 => Value::Array((0..rng.below(4)).map(|_| random_value(rng, depth - 1)).collect()),
        _ => {
            let mut o = Object::new();
            for _ in 0..rng.below(4) {
                o.insert(random_string(rng), random_value(rng, depth - 1));
            }
            Value::Object(o)
        }
    }
}

#[test]
fn values_round_trip() {
    let mut rng = Rng(0x5EED_0001);
    for _ in 0..3000 {
        let v = random_value(&mut rng, 4);
        let compact = to_string(&v);
        let back = parse(compact.as_str()).unwrap_or_else(|e| panic!("{compact}: {e}"));
        assert_eq!(back, v);
        assert_eq!(to_string(&back), compact, "the same digits and escapes come back");
        let pretty = to_string_pretty(&v);
        assert_eq!(parse(pretty.as_str()).unwrap(), v);
        // The streaming reader, one byte at a time, agrees.
        let trickled = rattlejson::parse_reader(Trickle(pretty.as_bytes()), &Options::default()).unwrap();
        assert_eq!(to_string(&trickled), compact);
    }
}

#[test]
fn repair_leaves_valid_json_alone() {
    let mut rng = Rng(0x5EED_0002);
    for _ in 0..2000 {
        let v = random_value(&mut rng, 4);
        // JSON allows a byte order mark at the start, so it must stay too.
        let marked = format!("\u{feff}{}", to_string(&v));
        for text in [to_string(&v), to_string_pretty(&v), marked] {
            let r = repair(text.as_str()).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(r.text, text);
            assert!(r.fixes.is_empty(), "{text}: {:?}", r.fixes);
        }
    }
}

#[test]
fn canonical_form_is_stable() {
    let mut rng = Rng(0x5EED_0003);
    let mut checked = 0;
    for _ in 0..2000 {
        let v = random_value(&mut rng, 4);
        let canonical = match to_canonical_string(&v) {
            Ok(c) => c,
            // Numbers past a double's range have no canonical form.
            Err(e) => {
                assert_eq!(e.code(), rattlejson::ErrorCode::NumberOutOfRange);
                continue;
            }
        };
        checked += 1;
        assert!(is_canonical(canonical.as_bytes()), "{canonical}");
        assert_eq!(canonicalize(to_string_pretty(&v).as_bytes()).unwrap(), canonical);
        assert_eq!(canonicalize(canonical.as_bytes()).unwrap(), canonical);
    }
    assert!(checked > 1500);
}

/// Hands out at most a few bytes per read.
struct Trickle<'a>(&'a [u8]);

impl Read for Trickle<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.len().min(out.len()).min(3);
        out[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Ok(n)
    }
}

const NOISE: [&[u8]; 18] = [
    b",", b":", b"[", b"]", b"{", b"}", b"\"", b"\\", b" ", b"\n", b"0", b"-", b".", b"e", b"t", b"\xC3", b"\xFF",
    b"/*",
];

#[test]
fn broken_input_never_panics_and_both_parsers_agree() {
    let mut rng = Rng(0x5EED_0004);
    let mut repaired = 0;
    for _ in 0..20_000 {
        let v = random_value(&mut rng, 3);
        let mut bytes = if rng.below(2) == 0 { to_string(&v) } else { to_string_pretty(&v) }.into_bytes();
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(bytes.len() + 1);
            match rng.below(3) {
                0 => {
                    let noise = *rng.pick(&NOISE);
                    bytes.splice(at..at, noise.iter().copied());
                }
                1 => {
                    if at < bytes.len() {
                        bytes.remove(at);
                    }
                }
                _ => bytes.truncate(at),
            }
        }
        let whole = parse_with(&bytes, &Options::default());
        let streamed = rattlejson::parse_reader(Trickle(&bytes), &Options::default());
        match (&whole, &streamed) {
            (Ok(a), Ok(b)) => assert_eq!(to_string(a), to_string(b)),
            (Err(a), Err(b)) => {
                assert_eq!((a.code(), a.position()), (b.code(), b.position()), "{:?}", String::from_utf8_lossy(&bytes))
            }
            _ => panic!("parsers disagree on {:?}", String::from_utf8_lossy(&bytes)),
        }
        if let Err(e) = &whole {
            // Every error points inside the input, or just past its end.
            assert!(e.offset() <= bytes.len());
            let _ = e.frame(&bytes);
        }
        if let Ok(text) = std::str::from_utf8(&bytes) {
            if let Ok(r) = repair(text) {
                repaired += 1;
                // The output is valid, and repairing it again changes nothing.
                let again = repair(r.text.as_str()).unwrap();
                assert!(again.fixes.is_empty(), "{text:?} → {:?} → {:?}", r.text, again.fixes);
                if whole.is_ok() {
                    // Valid JSON comes back as it was.
                    assert_eq!(r.text, text);
                    assert!(r.fixes.is_empty());
                }
            }
        }
    }
    assert!(repaired > 10_000, "repaired {repaired}");
}

#[test]
fn number_grammar_matches_the_parser() {
    let mut rng = Rng(0x5EED_0005);
    let alphabet = ['0', '1', '9', '-', '+', '.', 'e', 'E'];
    for _ in 0..50_000 {
        let length = 1 + rng.below(7);
        let text: String = (0..length).map(|_| *rng.pick(&alphabet)).collect();
        let by_grammar = Number::parse(text.as_str()).is_some();
        let by_parser = parse(text.as_str()).is_ok();
        assert_eq!(by_grammar, by_parser, "{text}");
        if by_grammar && !text.contains(['.', 'e', 'E']) {
            assert_eq!(Number::parse(text.as_str()).unwrap().as_i64(), text.parse::<i64>().ok(), "{text}");
        }
    }
}

fn paths(v: &Value, here: &Pointer, out: &mut Vec<Pointer>) {
    out.push(here.clone());
    match v {
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                paths(item, &here.join(i.to_string()), out);
            }
        }
        Value::Object(o) => {
            for (k, item) in o.iter() {
                paths(item, &here.join(k.clone()), out);
            }
        }
        _ => {}
    }
}

#[test]
fn pointers_and_patches() {
    let mut rng = Rng(0x5EED_0006);
    for _ in 0..1000 {
        let v = random_value(&mut rng, 4);
        let mut all = Vec::new();
        paths(&v, &Pointer::root(), &mut all);
        for p in &all {
            let text = p.to_string();
            let back = Pointer::parse(text.as_str()).unwrap();
            assert_eq!(&back, p);
            assert_eq!(Pointer::parse_fragment(p.to_fragment().as_str()).unwrap(), *p);
            let target = p.get(&v).expect("every listed path exists").clone();
            if p.is_root() {
                continue;
            }
            // Removing a value and adding it back gives the same document,
            // and a failing test after it changes nothing.
            let mut doc = v.clone();
            let ops = vec![
                Operation::Test { path: p.clone(), value: target.clone() },
                Operation::Remove { path: p.clone() },
                Operation::Add { path: p.clone(), value: target.clone() },
            ];
            Patch::new(ops).apply(&mut doc).unwrap();
            assert_eq!(doc, v);
            let failing = Patch::new(vec![
                Operation::Remove { path: p.clone() },
                Operation::Test { path: Pointer::root(), value: Value::from("never") },
            ]);
            assert!(failing.apply(&mut doc).is_err());
            assert_eq!(doc, v);
        }
    }
}

#[test]
fn diff_then_apply_gives_the_target() {
    let mut rng = Rng(0x5EED_0007);
    for _ in 0..3000 {
        let from = random_value(&mut rng, 4);
        let to = random_value(&mut rng, 4);
        let patch = diff(&from, &to);
        let mut doc = from.clone();
        patch.apply(&mut doc).unwrap_or_else(|e| panic!("{from} → {to}: {e}"));
        assert_eq!(doc, to, "{from} → {to} by {}", patch.to_value());
        assert!(diff(&to, &to).operations().is_empty());
        // The patch survives a trip through JSON text.
        let text = patch.to_value().to_string();
        assert_eq!(Patch::parse(text.as_str()).unwrap(), patch);
    }
}
