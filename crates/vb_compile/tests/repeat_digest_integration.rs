#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::parse_workflow_source;
use vb_compile::{compile_source, compile_workflow};

const HEADER: &str =
    "version: velvet-ballistics/v1\nname: repeat_digest_integration\nwhen:\n  manual: {}\nsteps:\n";

fn workflow_yaml(steps: &str) -> String {
    let mut yaml = String::from(HEADER);
    yaml.push_str(steps);
    yaml
}

fn compile_workflow_from_yaml(steps: &str) -> Result<vb_core::CompiledWorkflow, String> {
    let yaml = workflow_yaml(steps);
    compile_workflow(yaml.as_bytes()).map_err(|errors| {
        errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

fn compile_source_from_yaml(steps: &str) -> Result<vb_core::CompiledWorkflow, String> {
    let yaml = workflow_yaml(steps);
    let source = parse_workflow_source(&yaml).map_err(|e| e.to_string())?;
    compile_source(&source).map_err(|errors| {
        errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

#[test]
fn test_compile_workflow_repeat_digest() -> Result<(), String> {
    let steps_a = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt_a\n          set:\n            output: attempted\n            value: \"42\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_b = "  - id: retry\n    repeat:\n      max_attempts: 7\n      steps:\n        - id: attempt_b\n          set:\n            output: attempted\n            value: \"42\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_c = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt_c\n          set:\n            output: attempted\n            value: \"99\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_a = compile_workflow_from_yaml(steps_a)?;
    let wf_b = compile_workflow_from_yaml(steps_b)?;
    let wf_c = compile_workflow_from_yaml(steps_c)?;

    check_assert_ne!(
        wf_a.digest(),
        wf_b.digest(),
        "compile_workflow: different max_attempts (3 vs 7) must produce different digests"
    );

    check_assert_ne!(
        wf_a.digest(),
        wf_c.digest(),
        "compile_workflow: different body Set value (42 vs 99) must produce different digests"
    );

    check_assert_ne!(
        wf_b.digest(),
        wf_c.digest(),
        "compile_workflow: both max_attempts and body differ must produce different digests"
    );
    Ok(())
}

#[test]
fn test_compile_workflow_repeat_digest_empty_body() -> Result<(), String> {
    let steps_max3 = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: inner\n          set:\n            output: a\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_max5 = "  - id: retry\n    repeat:\n      max_attempts: 5\n      steps:\n        - id: inner\n          set:\n            output: a\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf3 = compile_workflow_from_yaml(steps_max3)?;
    let wf5 = compile_workflow_from_yaml(steps_max5)?;

    check_assert_ne!(
        wf3.digest(),
        wf5.digest(),
        "compile_workflow: different max_attempts with empty body must produce different digests"
    );
    Ok(())
}

#[test]
fn test_compile_workflow_repeat_digest_idempotent() -> Result<(), String> {
    let steps = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf1 = compile_workflow_from_yaml(steps)?;
    let wf2 = compile_workflow_from_yaml(steps)?;

    check_assert_eq!(
        wf1.digest(),
        wf2.digest(),
        "compile_workflow: identical repeat config must produce identical digest"
    );
    Ok(())
}

#[test]
fn test_compile_source_repeat_digest() -> Result<(), String> {
    let steps_a = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt_a\n          set:\n            output: attempted\n            value: \"42\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_b = "  - id: retry\n    repeat:\n      max_attempts: 7\n      steps:\n        - id: attempt_b\n          set:\n            output: attempted\n            value: \"42\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_c = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt_c\n          set:\n            output: attempted\n            value: \"99\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_a = compile_source_from_yaml(steps_a)?;
    let wf_b = compile_source_from_yaml(steps_b)?;
    let wf_c = compile_source_from_yaml(steps_c)?;

    check_assert_ne!(
        wf_a.digest(),
        wf_b.digest(),
        "compile_source: different max_attempts (3 vs 7) must produce different digests"
    );

    check_assert_ne!(
        wf_a.digest(),
        wf_c.digest(),
        "compile_source: different body Set value (42 vs 99) must produce different digests"
    );
    Ok(())
}

#[test]
fn test_compile_source_repeat_digest_empty_body() -> Result<(), String> {
    let steps_max3 = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: inner\n          set:\n            output: a\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_max5 = "  - id: retry\n    repeat:\n      max_attempts: 5\n      steps:\n        - id: inner\n          set:\n            output: a\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf3 = compile_source_from_yaml(steps_max3)?;
    let wf5 = compile_source_from_yaml(steps_max5)?;

    check_assert_ne!(
        wf3.digest(),
        wf5.digest(),
        "compile_source: different max_attempts with empty body must produce different digests"
    );
    Ok(())
}

#[test]
fn test_compile_source_repeat_digest_idempotent() -> Result<(), String> {
    let steps = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf1 = compile_source_from_yaml(steps)?;
    let wf2 = compile_source_from_yaml(steps)?;

    check_assert_eq!(
        wf1.digest(),
        wf2.digest(),
        "compile_source: identical repeat config must produce identical digest"
    );
    Ok(())
}

#[test]
fn test_compile_workflow_repeat_digest_max_u16_boundary() -> Result<(), String> {
    let steps_max = "  - id: retry\n    repeat:\n      max_attempts: 65535\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf1 = compile_workflow_from_yaml(steps_max)?;
    let wf2 = compile_workflow_from_yaml(steps_max)?;

    check_assert_eq!(
        wf1.digest(),
        wf2.digest(),
        "compile_workflow: identical max_attempts=u16::MAX configs must produce identical digest"
    );
    Ok(())
}

#[test]
fn test_compile_workflow_repeat_digest_identical_body_different_output_names() -> Result<(), String>
{
    let steps_a = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: s1\n          set:\n            output: alpha\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_b = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: s1\n          set:\n            output: beta\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_a = compile_workflow_from_yaml(steps_a)?;
    let wf_b = compile_workflow_from_yaml(steps_b)?;

    check_assert_ne!(
        wf_a.digest(),
        wf_b.digest(),
        "compile_workflow: different output names in repeat body must produce different digests"
    );
    Ok(())
}

#[test]
fn test_compile_source_repeat_digest_min_attempts() -> Result<(), String> {
    let steps_min = "  - id: retry\n    repeat:\n      max_attempts: 1\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf1 = compile_source_from_yaml(steps_min)?;
    let wf2 = compile_source_from_yaml(steps_min)?;

    check_assert_eq!(
        wf1.digest(),
        wf2.digest(),
        "compile_source: identical max_attempts=1 configs must produce identical digest"
    );
    Ok(())
}

#[test]
fn test_repeat_digest_cross_path_equivalent() -> Result<(), String> {
    let steps = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_workflow = compile_workflow_from_yaml(steps)?;
    let wf_source = compile_source_from_yaml(steps)?;

    check_assert_eq!(
        wf_workflow.digest(),
        wf_source.digest(),
        "compile_workflow and compile_source must produce identical digest"
    );
    Ok(())
}
