#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(parts) = postcard::from_bytes::<vb_core::WorkflowParts>(data) {
        let slot_count_in = parts.slot_count;
        if let Ok(workflow) = vb_core::CompiledWorkflow::try_from_parts(parts) {
            assert_eq!(
                workflow.slot_count(),
                slot_count_in,
                "decoded CompiledWorkflow slot_count must equal parts.slot_count"
            );
        }
    }

    fuzz_lib::fuzz_compiled_ir(data);
});
