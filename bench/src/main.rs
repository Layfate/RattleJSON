//! Throughput of RattleJSON against serde_json, on generated documents.
//!
//! `cargo run --release -p rattlejson-bench [MiB]` (default 8 MiB per document).
//! Each figure is the median of nine runs, in MiB of input per second.

use std::hint::black_box;
use std::time::Instant;

/// A fixed-seed generator, so every run measures the same documents.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

const WORDS: [&str; 12] = [
    "rattle",
    "json",
    "snake",
    "verified",
    "café",
    "naïve",
    "東京",
    "😀 emoji",
    "line\nbreak",
    "quote\"d",
    "tab\tbed",
    "plain",
];

/// Records like an API's response: objects of strings, integers and flags.
fn records(size: usize, rng: &mut Rng) -> String {
    let mut out = String::from("[");
    let mut id = 0u64;
    while out.len() < size {
        if id > 0 {
            out.push(',');
        }
        let name = WORDS[rng.below(12) as usize];
        let escaped = serde_json::to_string(name).unwrap_or_default();
        out.push_str(&format!(
            r#"{{"id":{id},"name":{escaped},"active":{},"score":{},"tags":["a","b",{escaped}],"owner":{{"login":"user{}","site":null}}}}"#,
            rng.below(2) == 0,
            rng.below(100_000),
            rng.below(1000)
        ));
        id += 1;
    }
    out.push(']');
    out
}

/// Arrays of floating-point coordinates, like GeoJSON.
fn numbers(size: usize, rng: &mut Rng) -> String {
    let mut out = String::from("[");
    let mut first = true;
    while out.len() < size {
        if !first {
            out.push(',');
        }
        first = false;
        let x = (rng.below(360_000_000) as f64) / 1e6 - 180.0;
        let y = (rng.below(180_000_000) as f64) / 1e6 - 90.0;
        out.push_str(&format!("[{x},{y}]"));
    }
    out.push(']');
    out
}

/// Long strings with escapes and non-ASCII text.
fn strings(size: usize, rng: &mut Rng) -> String {
    let mut out = String::from("[");
    let mut first = true;
    while out.len() < size {
        if !first {
            out.push(',');
        }
        first = false;
        let mut s = String::new();
        for _ in 0..20 {
            s.push_str(WORDS[rng.below(12) as usize]);
            s.push(' ');
        }
        out.push_str(&serde_json::to_string(&s).unwrap_or_default());
    }
    out.push(']');
    out
}

fn median_mib_per_s<F: FnMut()>(bytes: usize, mut f: F) -> f64 {
    f();
    let mut rates = Vec::new();
    for _ in 0..9 {
        let start = Instant::now();
        f();
        let seconds = start.elapsed().as_secs_f64();
        rates.push(bytes as f64 / (1024.0 * 1024.0) / seconds);
    }
    rates.sort_by(|a, b| a.total_cmp(b));
    rates[rates.len() / 2]
}

fn main() {
    let mib: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(8);
    let size = mib << 20;
    let mut rng = Rng(0x00C0_FFEE);
    let documents = [
        ("records", records(size, &mut rng)),
        ("numbers", numbers(size, &mut rng)),
        ("strings", strings(size, &mut rng)),
    ];

    println!(
        "{:<10} {:>14} {:>16} {:>14} {:>14} {:>16}",
        "document", "rattlejson", "rattlejson", "serde_json", "rattlejson", "serde_json"
    );
    println!("{:<10} {:>14} {:>16} {:>14} {:>14} {:>16}", "", "parse", "validate", "parse", "write", "write");
    for (name, text) in &documents {
        let bytes = text.len();
        let options = rattlejson::Options::default();
        let parse = median_mib_per_s(bytes, || {
            black_box(rattlejson::parse_with(black_box(text.as_bytes()), &options).ok());
        });
        let validate = median_mib_per_s(bytes, || {
            black_box(rattlejson::validate(black_box(text.as_bytes()), &options).ok());
        });
        let serde_parse = median_mib_per_s(bytes, || {
            black_box(serde_json::from_str::<serde_json::Value>(black_box(text)).ok());
        });
        let ours = rattlejson::parse(text).expect("generated JSON parses");
        let theirs: serde_json::Value = serde_json::from_str(text).expect("generated JSON parses");
        let write = median_mib_per_s(bytes, || {
            black_box(rattlejson::to_string(black_box(&ours)));
        });
        let serde_write = median_mib_per_s(bytes, || {
            black_box(serde_json::to_string(black_box(&theirs)).ok());
        });
        println!(
            "{:<10} {:>9.0} MiB/s {:>11.0} MiB/s {:>9.0} MiB/s {:>9.0} MiB/s {:>11.0} MiB/s",
            name, parse, validate, serde_parse, write, serde_write
        );
    }
}
