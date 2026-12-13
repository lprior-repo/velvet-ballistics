#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_compile::compile_source;
use vb_compile::parse_workflow_source;

fuzz_target!(|data: &[u8]| {
    if data.len() < 8 {
        return;
    }

    let int_bytes: [u8; 8] = match data.get(..8).and_then(|bytes| bytes.try_into().ok()) {
        Some(b) => b,
        None => return,
    };
    let int_val: i64 = i64::from_le_bytes(int_bytes);

    let Some(string_data) = data.get(8..) else {
        return;
    };
    let string_val = String::from_utf8_lossy(string_data).into_owned();

    let yaml_int = format!(
        "version: velvet-ballistics/v1\nname: fuzz_int\nwhen:\n  manual: {{}}\nsteps:\n  - id: done\n    finish:\n      result: {int_val}\n"
    );

    if let Ok(source) = parse_workflow_source(&yaml_int) {
        assert!(
            !source.steps().is_empty(),
            "parse_workflow_source Ok returned 0 steps (int path)"
        );
        match compile_source(&source) {
            Ok(workflow) => assert!(
                workflow.node_count() > 0,
                "compile_source Ok returned 0 nodes (int path)"
            ),
            Err(errors) => assert!(
                !errors.is_empty(),
                "compile_source Err with empty errors vec (int path)"
            ),
        }
    }

    let clean_name = sanitize_output_name(&string_val);

    let yaml_str = format!(
        "version: velvet-ballistics/v1\nname: fuzz_str\nwhen:\n  manual: {{}}\nsteps:\n  - id: set_step\n    set:\n      output: {clean_name}\n      value: \"10\"\n  - id: done\n    finish:\n      result: \"{clean_name}\"\n"
    );

    if let Ok(source) = parse_workflow_source(&yaml_str) {
        assert!(
            !source.steps().is_empty(),
            "parse_workflow_source Ok returned 0 steps (str path)"
        );
        match compile_source(&source) {
            Ok(workflow) => assert!(
                workflow.node_count() > 0,
                "compile_source Ok returned 0 nodes (str path)"
            ),
            Err(errors) => assert!(
                !errors.is_empty(),
                "compile_source Err with empty errors vec (str path)"
            ),
        }
    }
});

fn sanitize_output_name(input: &str) -> String {
    let filtered: String = input
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .take(64)
        .collect();

    if filtered.is_empty() {
        "v_empty".to_string()
    } else if filtered.chars().next().is_none_or(|c| c.is_numeric()) {
        format!("v_{filtered}")
    } else {
        filtered
    }
}
