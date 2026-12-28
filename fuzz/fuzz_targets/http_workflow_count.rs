#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_http::{DecodeLimits, decode_workflow_count_body};

fuzz_target!(|data: &[u8]| {
    let Ok(limits) = DecodeLimits::new(65536, 32, 8192, 4096) else {
        return;
    };
    if let Ok(count) = decode_workflow_count_body(data, limits) {
        let canonical = format!(r#"{{"total_count":{}}}"#, count.get());
        assert_eq!(
            decode_workflow_count_body(canonical.as_bytes(), limits),
            Ok(count)
        );
    }
});
