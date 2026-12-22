//! Timing, shared with `rattlejson-bench`, which includes this file.

use std::time::Instant;

const MIB: f64 = 1024.0 * 1024.0;

/// Runs `operation` on `bytes` of input for about `seconds`, and prints the
/// median rate in MiB/s and the process's peak memory in KiB.
///
/// The peak is 0 where /proc doesn't tell it.
pub fn report<F: FnMut()>(bytes: usize, seconds: f64, mut operation: F) {
    // The first run warms the caches and the heap.
    operation();
    let mut rates: Vec<f64> = Vec::new();
    let start = Instant::now();
    while rates.len() < 5 || start.elapsed().as_secs_f64() < seconds {
        let round = Instant::now();
        operation();
        rates.push(bytes as f64 / MIB / round.elapsed().as_secs_f64());
    }
    rates.sort_by(|a, b| a.total_cmp(b));
    println!("{:.1} {}", rates[rates.len() / 2], peak_kib());
}

fn peak_kib() -> u64 {
    let status = match std::fs::read_to_string("/proc/self/status") {
        Ok(status) => status,
        Err(_) => return 0,
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let digits = rest.trim().trim_end_matches(" kB");
            return digits.parse().unwrap_or(0);
        }
    }
    0
}
