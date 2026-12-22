//! Writes `src/kernel.rs`: `kernel/src/lib.rt` with the contracts taken out,
//! so that stock Rust runs the code that Rattle proves. Run it after changing
//! `kernel/src/lib.rt`; its test fails while the two differ.
//!
//! ```sh
//! cargo run -p kernel-twin
//! ```

use std::fs;
use std::path::{Path, PathBuf};

const HEADER: &str = "// Written by kernel/twin from kernel/src/lib.rt. Don't edit it: change that file, then run\n\
                      // cargo run -p kernel-twin\n\n";

/// Where the `{ .. }` that starts at or after `from` ends. Contracts hold no
/// braces but matching ones, since they have no text or character literals.
fn after_braces(source: &str, from: usize) -> usize {
    let mut depth = 0usize;
    for (i, c) in source[from..].char_indices() {
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                return from + i + 1;
            }
        }
    }
    panic!("a contract's braces don't match");
}

/// Takes out what only Rattle reads: the crate's targets, `#[total]`, and the
/// `requires` and `ensures` clauses between a signature and its body.
fn without_contracts(source: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    let mut had_clause = false;
    while i < source.len() {
        let end = source[i..].find('\n').map_or(source.len(), |n| i + n + 1);
        let line = &source[i..end];
        let word = line.trim_start();
        if word.starts_with("#[total]") || word.starts_with("#![targets(") {
            i = end;
        } else if word.starts_with("ensures ") || word.starts_with("requires ") {
            i = after_braces(source, i);
            assert_eq!(source.as_bytes().get(i), Some(&b'\n'), "a clause ends its line");
            i += 1;
            had_clause = true;
        } else {
            if had_clause {
                assert_eq!(line, "{\n", "a body follows its contract");
                assert_eq!(out.pop(), Some('\n'));
                out.push(' ');
                had_clause = false;
            }
            out.push_str(line);
            i = end;
        }
    }
    // The removed attribute leaves two blank lines behind.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out
}

/// The twin's path, and what it should hold.
fn twin() -> (PathBuf, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = fs::read_to_string(root.join("kernel/src/lib.rt")).expect("kernel/src/lib.rt");
    let text = format!("{HEADER}{}", without_contracts(&source.replace("\r\n", "\n")));
    (root.join("src/kernel.rs"), text)
}

fn main() {
    let (path, text) = twin();
    fs::write(&path, text).expect("src/kernel.rs");
    println!("wrote {}", path.display());
}

#[test]
fn stock_rust_runs_the_proved_kernels() {
    let (path, expected) = twin();
    let found = fs::read_to_string(path).unwrap().replace("\r\n", "\n");
    assert!(found == expected, "src/kernel.rs is stale: run `cargo run -p kernel-twin`");
}

#[test]
fn contracts_come_out_whole() {
    let source = "#![targets(\"x\")]\n\n/// A.\n#[total]\npub fn f(a: u8) -> u8\n    requires { a < 3 }\n    ensures big { { a } }\n{\n    a\n}\n";
    assert_eq!(without_contracts(source), "\n/// A.\npub fn f(a: u8) -> u8 {\n    a\n}\n");
}
