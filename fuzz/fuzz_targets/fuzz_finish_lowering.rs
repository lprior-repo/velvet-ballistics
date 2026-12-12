#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use vb_compile::{SlotCompiler, lower_finish};
use vb_core::ids::{SlotIdx, StepIdx};

fn fuzz_finish_lowering(id_raw: u16, result_raw: u16) {
    let id = StepIdx::new(id_raw);
    let result = SlotIdx::new(result_raw);

    let mut builder = SlotCompiler::new();
    let _result = lower_finish(id, result, &mut builder);
}

fuzz_target!(|data: (u16, u16)| {
    let (id_raw, result_raw) = data;
    fuzz_finish_lowering(id_raw, result_raw);
});
