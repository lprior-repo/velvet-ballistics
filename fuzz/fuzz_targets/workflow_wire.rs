#![no_main]

#[macro_use]
#[path = "../../crates/vb_core/tests/common/checks.rs"]
mod checks;

#[path = "../../crates/vb_core/tests/workflow_wire/oracle.rs"]
mod oracle;

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| assert!(oracle::check(bytes).is_ok()));
