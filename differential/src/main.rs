//! Compares the parsers on the conformance suite, on random documents and on
//! damaged ones, and prints what it found.
//!
//! ```sh
//! cargo run --release -p rattlejson-differential -- [ROUNDS] [SEED]
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use differential::{Agreement, Peer, check};
use generate::Rng;

mod generate;

#[derive(Default)]
struct Tally {
    counts: BTreeMap<(Peer, Agreement), usize>,
    disagreements: Vec<String>,
}

impl Tally {
    fn compare(&mut self, name: &str, data: &[u8]) {
        for peer in Peer::ALL {
            match check(data, peer) {
                Ok(agreement) => *self.counts.entry((peer, agreement)).or_default() += 1,
                Err(d) => self.disagreements.push(format!(
                    "{name}: {:?}\n  rattlejson: {}\n  {}: {}",
                    String::from_utf8_lossy(&data[..data.len().min(200)]),
                    d.ours,
                    peer.name(),
                    d.theirs
                )),
            }
        }
    }

    fn count(&self, peer: Peer, agreement: Agreement) -> usize {
        self.counts.get(&(peer, agreement)).copied().unwrap_or(0)
    }
}

fn suite() -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/data/JSONTestSuite/test_parsing");
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(folder).expect("the vendored JSONTestSuite").map(|entry| entry.unwrap().path()).collect();
    files.sort();
    files
}

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1).map(|a| a.parse::<u64>().expect("a number"));
    let rounds = arguments.next().unwrap_or(200_000);
    let seed = arguments.next().unwrap_or(8259);

    let mut tally = Tally::default();
    let mut texts = Vec::new();
    for file in suite() {
        let data = std::fs::read(&file).unwrap();
        tally.compare(&file.file_name().unwrap().to_string_lossy(), &data);
        if data.len() < 2000 {
            texts.push(data);
        }
    }
    let files = texts.len();
    let mut rng = Rng::new(seed);
    for round in 0..rounds {
        let document = generate::document(&mut rng);
        tally.compare(&format!("document {round}"), document.as_bytes());
        // Damage it, or one of the suite's files.
        let source = if rng.below(4) == 0 { &texts[rng.below(files)] } else { document.as_bytes() };
        let damaged = generate::damage(&mut rng, source);
        tally.compare(&format!("damaged {round}"), &damaged);
    }

    println!("| Compared with | Both read the same value | Both refuse | Known differences | Unexplained |");
    println!("|---|---:|---:|---:|---:|");
    let mut known = BTreeMap::new();
    for peer in Peer::ALL {
        let mut differences = 0;
        for ((of, agreement), count) in &tally.counts {
            if let (true, Agreement::Differs(k)) = (*of == peer, agreement) {
                differences += count;
                known.insert((peer, *k), *count);
            }
        }
        let unexplained = tally.disagreements.iter().filter(|d| d.contains(&format!("\n  {}: ", peer.name()))).count();
        println!(
            "| {} | {} | {} | {differences} | {unexplained} |",
            peer.name(),
            tally.count(peer, Agreement::Accepted),
            tally.count(peer, Agreement::Rejected),
        );
    }
    println!();
    for ((peer, difference), count) in known {
        println!("- {}, {count} times: {}", peer.name(), difference.describe());
    }
    if tally.disagreements.is_empty() {
        return ExitCode::SUCCESS;
    }
    for disagreement in tally.disagreements.iter().take(40) {
        eprintln!("\n{disagreement}");
    }
    eprintln!("\n{} unexplained differences (seed {seed})", tally.disagreements.len());
    ExitCode::FAILURE
}
