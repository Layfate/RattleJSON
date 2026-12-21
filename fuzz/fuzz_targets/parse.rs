#![no_main]
use std::io::Read;

use libfuzzer_sys::fuzz_target;
use rattlejson::{Options, parse_reader, parse_with, to_string};

/// Hands out a few bytes per read, so tokens are split across reads.
struct Trickle<'a>(&'a [u8], usize);

impl Read for Trickle<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.len().min(out.len()).min(self.1);
        out[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Ok(n)
    }
}

// Parsing never panics; the streaming path agrees with the slice path, errors
// and positions included; and whatever parses writes back to the same text.
fuzz_target!(|data: &[u8]| {
    let options = Options::default();
    let whole = parse_with(data, &options);
    let chunk = 1 + data.first().map(|b| usize::from(*b % 7)).unwrap_or(0);
    let streamed = parse_reader(Trickle(data, chunk), &options);
    match (&whole, &streamed) {
        (Ok(a), Ok(b)) => assert_eq!(to_string(a), to_string(b)),
        (Err(a), Err(b)) => assert_eq!((a.code(), a.position()), (b.code(), b.position())),
        _ => panic!("slice and stream disagree"),
    }
    if let Ok(value) = whole {
        let text = to_string(&value);
        let again = parse_with(text.as_bytes(), &options).expect("written JSON parses");
        assert_eq!(to_string(&again), text);
        assert_eq!(again, value);
    }
    if let Err(e) = parse_with(data, &options) {
        assert!(e.offset() <= data.len());
        let _ = e.frame(data);
    }
});
