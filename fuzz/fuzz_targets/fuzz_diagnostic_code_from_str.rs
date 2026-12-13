#![no_main]

use libfuzzer_sys::fuzz_target;
use std::str::FromStr;

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(data) else {
        return;
    };

    match vb_core::diagnostic::DiagnosticCode::from_str(s) {
        Ok(_) | Err(_) => {}
    }
});
