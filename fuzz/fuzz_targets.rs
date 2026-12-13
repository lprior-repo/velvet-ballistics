
pub fn yaml_events(data: &[u8]) {
    fuzz_lib::fuzz_yaml_events(data);
}

pub fn ipc_frame(data: &[u8]) {
    fuzz_lib::fuzz_ipc_frame(data);
}

pub fn journal_event(data: &[u8]) {
    fuzz_lib::fuzz_journal_event(data);
}

pub fn expression(data: &[u8]) {
    fuzz_lib::fuzz_expression(data);
}

pub fn compiled_ir(data: &[u8]) {
    fuzz_lib::fuzz_compiled_ir(data);
}

pub fn generated_compare(data: &[u8]) {
    fuzz_lib::fuzz_generated_compare(data);
}

pub fn expr_bytecode(data: &[u8]) {
    fuzz_lib::fuzz_expr_bytecode(data);
}

pub fn taint_propagation(data: &[u8]) {
    fuzz_lib::fuzz_taint_propagation(data);
}

pub fn resource_budget(data: &[u8]) {
    fuzz_lib::fuzz_resource_budget(data);
}

pub fn expr_eval(data: &[u8]) {
    fuzz_lib::fuzz_expr_eval(data);
}

pub fn accessor_traversal(data: &[u8]) {
    fuzz_lib::fuzz_accessor_traversal(data);
}

pub fn slot_value_roundtrip(data: &[u8]) {
    fuzz_lib::fuzz_slot_value_roundtrip(data);
}

pub fn admission_fuzz(data: &[u8]) {
    fuzz_lib::fuzz_admission_fuzz(data);
}

pub fn action_tracker(data: &[u8]) {
    fuzz_lib::fuzz_action_tracker(data);
}
