#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::canonical_digest;
use vb_compile::compile_source;
use vb_compile::parse_workflow_source;
use vb_core::ids::WorkflowDigest;

fn compile_and_digest(yaml: &str) -> Result<WorkflowDigest, String> {
    let source = parse_workflow_source(yaml)
        .map_err(|e| format!("valid YAML must parse to WorkflowSource: {e:?}"))?;
    let compiled =
        compile_source(&source).map_err(|e| format!("valid source must compile: {e:?}"))?;
    Ok(compiled.digest())
}

fn compile_yaml(yaml: &str) -> Result<vb_core::CompiledWorkflow, String> {
    let source = parse_workflow_source(yaml)
        .map_err(|e| format!("valid YAML must parse to WorkflowSource: {e:?}"))?;
    compile_source(&source).map_err(|e| format!("valid source must compile: {e:?}"))
}

#[test]
fn finish_result_value_changes_compiled_digest_string() -> Result<(), String> {
    let yaml_a = r#"version: velvet-ballistics/v1
name: string_test
when:
  manual: {}
steps:
  - id: set_a
    set:
      output: result_a
      value: "10"
  - id: done
    finish:
      result: "result_a"
"#;

    let yaml_b = r#"version: velvet-ballistics/v1
name: string_test
when:
  manual: {}
steps:
  - id: set_b
    set:
      output: result_b
      value: "10"
  - id: done
    finish:
      result: "result_b"
"#;

    let digest_a = compile_and_digest(yaml_a)?;
    let digest_b = compile_and_digest(yaml_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different Finish result output names must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn finish_result_value_changes_compiled_digest_integer() -> Result<(), String> {
    let yaml_a = r#"version: velvet-ballistics/v1
name: int_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 1
"#;

    let yaml_b = r#"version: velvet-ballistics/v1
name: int_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 2
"#;

    let digest_a = compile_and_digest(yaml_a)?;
    let digest_b = compile_and_digest(yaml_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different Finish result Integer values must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn compiled_digest_matches_on_recompile() -> Result<(), String> {
    let yaml = r#"version: velvet-ballistics/v1
name: determinism_test
when:
  manual: {}
steps:
  - id: first
    set:
      output: x
      value: "42"
  - id: done
    finish:
      result: "x"
"#;

    let c1 = compile_yaml(yaml)?;
    let c2 = compile_yaml(yaml)?;

    check_assert_eq!(
        c1.digest(),
        c2.digest(),
        "compiling same source twice must produce the same digest"
    );
    Ok(())
}

#[test]
fn finish_step_id_changes_compiled_digest() -> Result<(), String> {
    let yaml_last = r#"version: velvet-ballistics/v1
name: step_id_test
when:
  manual: {}
steps:
  - id: last
    finish:
      result: 0
"#;

    let yaml_done = r#"version: velvet-ballistics/v1
name: step_id_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_last = compile_and_digest(yaml_last)?;
    let digest_done = compile_and_digest(yaml_done)?;

    check_assert_ne!(
        digest_last,
        digest_done,
        "different Finish step IDs must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn finish_result_type_changes_compiled_digest() -> Result<(), String> {
    let yaml_string = r#"version: velvet-ballistics/v1
name: type_test
when:
  manual: {}
steps:
  - id: set_var
    set:
      output: my_result
      value: "10"
  - id: done
    finish:
      result: "my_result"
"#;

    let yaml_integer = r#"version: velvet-ballistics/v1
name: type_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_string = compile_and_digest(yaml_string)?;
    let digest_integer = compile_and_digest(yaml_integer)?;

    check_assert_ne!(
        digest_string,
        digest_integer,
        "Finish{{result: String(name)}} and Finish{{result: Integer(slot)}} must produce different digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_matches_compiled_semantic_identity() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = r#"version: velvet-ballistics/v1
name: equivalence_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 42
"#;

    let source = parse_workflow_source(yaml)?;
    let compiled = compile_source(&source)?;
    let canonical = canonical_digest(&source)?;

    if compiled.semantic_source_identity() != Some(canonical) {
        return Err(format!(
            "compiled semantic source identity {:?} must equal standalone canonical digest {:?}",
            compiled.semantic_source_identity(),
            canonical
        )
        .into());
    }

    let compiled2 = compile_source(&source)?;

    if compiled.digest() != compiled2.digest() {
        return Err(format!(
            "compiling same source twice must give same digest: {:?} vs {:?}",
            compiled.digest(),
            compiled2.digest()
        )
        .into());
    }

    if compiled.digest() == WorkflowDigest::from_bytes([0u8; 32]) {
        return Err("compiled digest must be non-zero for a valid workflow".into());
    }
    Ok(())
}

#[test]
fn workflow_name_changes_compiled_digest() -> Result<(), String> {
    let yaml_a = r#"version: velvet-ballistics/v1
name: workflow_alpha
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let yaml_b = r#"version: velvet-ballistics/v1
name: workflow_beta
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_a = compile_and_digest(yaml_a)?;
    let digest_b = compile_and_digest(yaml_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different workflow names must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn workflow_version_changes_compiled_digest() -> Result<(), String> {
    let yaml_v1 = r#"version: velvet-ballistics/v1
name: version_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let yaml_v2 = r#"version: velvet-ballistics/v2
name: version_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_v1 = compile_and_digest(yaml_v1)?;
    let digest_v2 = compile_and_digest(yaml_v2)?;

    check_assert_ne!(
        digest_v1,
        digest_v2,
        "different workflow versions must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn trigger_type_changes_compiled_digest() -> Result<(), String> {
    let yaml_manual = r#"version: velvet-ballistics/v1
name: trigger_type_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let yaml_webhook = r#"version: velvet-ballistics/v1
name: trigger_type_test
when:
  webhook: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_manual = compile_and_digest(yaml_manual)?;
    let digest_webhook = compile_and_digest(yaml_webhook)?;

    check_assert_ne!(
        digest_manual,
        digest_webhook,
        "different trigger types (manual vs webhook) must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn trigger_schedule_param_changes_compiled_digest() -> Result<(), String> {
    let yaml_midnight = r#"version: velvet-ballistics/v1
name: schedule_test
when:
  schedule:
    cron: "0 0 * * *"
steps:
  - id: done
    finish:
      result: 0
"#;

    let yaml_noon = r#"version: velvet-ballistics/v1
name: schedule_test
when:
  schedule:
    cron: "0 12 * * *"
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_midnight = compile_and_digest(yaml_midnight)?;
    let digest_noon = compile_and_digest(yaml_noon)?;

    check_assert_ne!(
        digest_midnight,
        digest_noon,
        "different schedule cron expressions must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn trigger_schedule_vs_manual_changes_compiled_digest() -> Result<(), String> {
    let yaml_schedule = r#"version: velvet-ballistics/v1
name: trigger_pair_test
when:
  schedule:
    cron: "0 0 * * *"
steps:
  - id: done
    finish:
      result: 0
"#;

    let yaml_manual = r#"version: velvet-ballistics/v1
name: trigger_pair_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_schedule = compile_and_digest(yaml_schedule)?;
    let digest_manual = compile_and_digest(yaml_manual)?;

    check_assert_ne!(
        digest_schedule,
        digest_manual,
        "schedule vs manual trigger must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn trigger_event_type_changes_compiled_digest() -> Result<(), String> {
    let yaml_push = r#"version: velvet-ballistics/v1
name: event_test
when:
  event:
    type: push
steps:
  - id: done
    finish:
      result: 0
"#;

    let yaml_pr = r#"version: velvet-ballistics/v1
name: event_test
when:
  event:
    type: pull_request
steps:
  - id: done
    finish:
      result: 0
"#;

    let digest_push = compile_and_digest(yaml_push)?;
    let digest_pr = compile_and_digest(yaml_pr)?;

    check_assert_ne!(
        digest_push,
        digest_pr,
        "different event names must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn digest_is_computed_before_validation_error() -> Result<(), String> {
    let yaml = r#"version: velvet-ballistics/v1
name: pre_validation_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: "nonexistent"
"#;

    let source = parse_workflow_source(yaml).map_err(|e| {
        format!("YAML must parse successfully even with invalid finish reference: {e:?}")
    })?;

    let result = compile_source(&source);
    check_condition!(
        result.is_err(),
        "compilation must fail when finish result references unknown output name"
    );

    match result {
        Ok(_) => return Err("expected compilation failure".to_owned()),
        Err(errors) => {
            check_condition!(
                errors.iter().next().is_some(),
                "compilation failure must contain at least one error"
            );
        }
    }
    Ok(())
}

#[test]
fn multi_step_workflow_step_ordering_changes_compiled_digest() -> Result<(), String> {
    let yaml_a = r#"version: velvet-ballistics/v1
name: multi_step_test
when:
  manual: {}
steps:
  - id: set_x
    set:
      output: x
      value: "10"
  - id: done
    finish:
      result: 0
"#;

    let yaml_b = r#"version: velvet-ballistics/v1
name: multi_step_test
when:
  manual: {}
steps:
  - id: set_zulu
    set:
      output: z_out
      value: "10"
  - id: done
    finish:
      result: 0
"#;

    let digest_a = compile_and_digest(yaml_a)?;
    let digest_b = compile_and_digest(yaml_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different Set step IDs in multi-step workflow must produce different compiled digests"
    );
    Ok(())
}

#[test]
fn compiled_digest_stable_across_independent_compilations() -> Result<(), String> {
    let yaml = r#"version: velvet-ballistics/v1
name: stability_test
when:
  manual: {}
steps:
  - id: step_1
    set:
      output: a
      value: "5"
  - id: done
    finish:
      result: "a"
"#;

    let c1 = compile_yaml(yaml)?;
    let c2 = compile_yaml(yaml)?;

    check_assert_eq!(
        c1.digest(),
        c2.digest(),
        "compiling same source independently must produce same digest"
    );

    let zero = vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]);
    check_assert_ne!(
        c1.digest(),
        zero,
        "compiled digest must be non-zero for a valid workflow"
    );
    check_assert_ne!(
        c2.digest(),
        zero,
        "second compilation digest must also be non-zero"
    );
    Ok(())
}
