//! `measure parse|validate|write FILE SECONDS` prints a rate in MiB/s and the
//! peak memory in KiB.

use std::hint::black_box;
use std::process::ExitCode;

use rattlejson::Options;

mod measure;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.len() != 3 {
        eprintln!("usage: measure parse|validate|write FILE SECONDS");
        return ExitCode::from(2);
    }
    let data = match std::fs::read(arguments[1].as_str()) {
        Ok(data) => data,
        Err(e) => {
            eprintln!("{}: {e}", arguments[1]);
            return ExitCode::from(2);
        }
    };
    let seconds: f64 = arguments[2].parse().unwrap_or(1.0);
    let options = Options::default();
    let size = data.len();
    match arguments[0].as_str() {
        "parse" => measure::report(size, seconds, || {
            black_box(rattlejson::parse_with(black_box(data.as_slice()), &options).is_ok());
        }),
        "validate" => measure::report(size, seconds, || {
            black_box(rattlejson::validate(black_box(data.as_slice()), &options).is_ok());
        }),
        "write" => {
            let value = match rattlejson::parse_with(data.as_slice(), &options) {
                Ok(value) => value,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            measure::report(size, seconds, || {
                black_box(rattlejson::to_string(black_box(&value)).len());
            });
        }
        other => {
            eprintln!("unknown operation {other}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
