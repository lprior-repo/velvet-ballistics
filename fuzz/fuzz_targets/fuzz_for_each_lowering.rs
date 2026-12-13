#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use vb_compile::{SlotCompiler, lower_for_each};
use vb_core::ids::{SlotIdx, StepIdx};

fn fuzz_for_each_lowering(step_ids: (u16, u16, u16), slot_ids: (u16, u16), limit: u32) {
    let (id_raw, body_raw, done_raw) = step_ids;
    let (input_raw, item_raw) = slot_ids;

    let id = StepIdx::new(id_raw);
    let input = SlotIdx::new(input_raw);
    let item_slot = SlotIdx::new(item_raw);
    let body = StepIdx::new(body_raw);
    let done = StepIdx::new(done_raw);

    let mut builder = SlotCompiler::new();
    let _result = lower_for_each(id, input, item_slot, limit, body, done, &mut builder);
}

fuzz_target!(|data: ((u16, u16, u16), (u16, u16), u32)| {
    let (step_ids, slot_ids, limit) = data;
    fuzz_for_each_lowering(step_ids, slot_ids, limit);
});
