//! Writes the benchmark's documents, and measures serde_json on them.
//! `bench/compare.py` runs this and the program in `native/`, which measures
//! RattleJSON.

use std::hint::black_box;

#[path = "../native/src/measure.rs"]
mod measure;

type Generator = fn(usize, &mut Rng) -> String;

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

fn usage() -> ! {
    eprintln!("usage: rattlejson-bench documents FOLDER MIB | parse FILE SECONDS | write FILE SECONDS");
    std::process::exit(2)
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [command, path, amount] = arguments.as_slice() else { usage() };
    if command == "documents" {
        let size = amount.parse::<usize>().unwrap_or_else(|_| usage()) << 20;
        let mut rng = Rng(0x00C0_FFEE);
        let generators: [(&str, Generator); 3] = [("records", records), ("numbers", numbers), ("strings", strings)];
        for (name, generate) in generators {
            let file = std::path::Path::new(path).join(format!("{name}.json"));
            std::fs::write(file, generate(size, &mut rng)).expect("the folder can be written to");
        }
        return;
    }
    let data = std::fs::read(path).expect("the file can be read");
    let seconds: f64 = amount.parse().unwrap_or_else(|_| usage());
    match command.as_str() {
        "parse" => measure::report(data.len(), seconds, || {
            black_box(serde_json::from_slice::<serde_json::Value>(black_box(&data)).is_ok());
        }),
        "write" => {
            let value: serde_json::Value = serde_json::from_slice(&data).expect("the file is JSON");
            measure::report(data.len(), seconds, || {
                black_box(serde_json::to_string(black_box(&value)).unwrap().len());
            });
        }
        _ => usage(),
    }
}
