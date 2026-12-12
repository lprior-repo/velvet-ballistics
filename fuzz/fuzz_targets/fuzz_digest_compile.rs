#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_compile::compile_source;
use vb_compile::parse_workflow_source;

fuzz_target!(|data: &[u8]| {
    let parsed = match parse_workflow_source_bytes(data) {
        Ok(source) => {
            assert!(
                !source.steps().is_empty(),
                "parse_workflow_source Ok returned 0 steps"
            );
            source
        }
        Err(()) => return,
    };

    match compile_source(&parsed) {
        Ok(workflow) => {
            assert!(
                workflow.node_count() > 0,
                "compile_source Ok returned 0 nodes"
            );
        }
        Err(errors) => {
            assert!(
                !errors.is_empty(),
                "compile_source Err with empty errors vec"
            );
        }
    }
});

fn parse_workflow_source_bytes(data: &[u8]) -> Result<vb_compile::WorkflowSource, ()> {
    let text = std::str::from_utf8(data).map_err(|_| ())?;
    parse_workflow_source(text).map_err(|_| ())
}
