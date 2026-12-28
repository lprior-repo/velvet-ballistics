#![no_main]

#[path = "../../crates/vb_core/tests/workflow_wire/oracle.rs"]
mod oracle;

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| oracle::check(bytes));
