#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use vb_compile::lower_set;
use vb_core::ids::{ConstIdx, SlotIdx, StepIdx};

fn fuzz_set_lowering(id_raw: u16, output_raw: u16, value_raw: u16, next: Option<u16>) {
    let id = StepIdx::new(id_raw);
    let output = SlotIdx::new(output_raw);
    let value = ConstIdx::new(value_raw);
    let next_step = next.map(StepIdx::new);

    let _result = lower_set(id, output, value, next_step);
}

fuzz_target!(|data: (u16, u16, u16, Option<u16>)| {
    let (id_raw, output_raw, value_raw, next) = data;
    fuzz_set_lowering(id_raw, output_raw, value_raw, next);
});
