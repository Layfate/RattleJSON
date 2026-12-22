#![no_main]
use differential::{Peer, check};
use libfuzzer_sys::fuzz_target;

// RattleJSON and serde_json accept the same texts and read the same values,
// but for documented differences. The other peers use SIMD code of their own,
// whose crashes would stop the fuzzer, so the command compares those.
fuzz_target!(|data: &[u8]| {
    if let Err(difference) = check(data, Peer::SerdeJson) {
        panic!("{difference:?}");
    }
});
