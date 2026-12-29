#![no_main]

#[path = "../src/ipc_query.rs"]
mod ipc_query;

libfuzzer_sys::fuzz_target!(|data: &[u8]| ipc_query::fuzz_ipc_query(data));
