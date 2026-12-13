#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    match vb_compile::parse_workflow_source(text) {
        Ok(source) => {
            assert!(
                !source.steps().is_empty(),
                "parse_workflow_source Ok returned 0 steps (validator bypassed)"
            );
        }
        Err(_yaml_error) => {}
    }
});
