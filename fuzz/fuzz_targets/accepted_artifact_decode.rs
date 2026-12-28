#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    fuzz_lib::fuzz_accepted_artifact_decode(bytes);
});
