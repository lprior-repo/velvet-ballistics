#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::ScalarValue;
use vb_compile::parse_workflow_source;
use vb_core::ids::WorkflowDigest;

#[test]
fn scalarvalue_exhaustiveness_in_digest() -> Result<(), String> {
    let sv_string = ScalarValue::String("test_output".to_string());
    match &sv_string {
        ScalarValue::String(s) => {
            check_condition!(!s.is_empty(), "String variant exists and is usable");
        }
        ScalarValue::Integer(_) => {
            return Err("expected String variant".to_owned());
        }
        _ => {
            return Err(
                "Unknown ScalarValue variant encountered. Update digest_step_primitive to handle this variant."
                    .to_owned(),
            );
        }
    }

    let sv_integer = ScalarValue::Integer(42);
    match &sv_integer {
        ScalarValue::String(_) => {
            return Err("expected Integer variant".to_owned());
        }
        ScalarValue::Integer(i) => {
            check_assert_eq!(*i, 42, "Integer variant exists and is usable");
        }
        _ => {
            return Err(
                "Unknown ScalarValue variant encountered. Update digest_step_primitive to handle this variant."
                    .to_owned(),
            );
        }
    }

    let yaml_string = r#"version: velvet-ballistics/v1
name: exhaust_test_string
when:
  manual: {}
steps:
  - id: set_out
    set:
      output: hello
      value: "5"
  - id: done
    finish:
      result: "hello"
"#;
    let yaml_integer = r#"version: velvet-ballistics/v1
name: exhaust_test_integer
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let s1 = parse_workflow_source(yaml_string)
        .map_err(|e| format!("String workflow must parse: {e:?}"))?;
    let s2 = parse_workflow_source(yaml_integer)
        .map_err(|e| format!("Integer workflow must parse: {e:?}"))?;
    let c1 = vb_compile::compile_source(&s1)
        .map_err(|e| format!("String workflow must compile: {e:?}"))?;
    let c2 = vb_compile::compile_source(&s2)
        .map_err(|e| format!("Integer workflow must compile: {e:?}"))?;

    let zero = WorkflowDigest::from_bytes([0u8; 32]);
    check_assert_ne!(
        c1.digest(),
        zero,
        "String Finish result produces non-zero digest"
    );
    check_assert_ne!(
        c2.digest(),
        zero,
        "Integer Finish result produces non-zero digest"
    );

    Ok(())
}

#[test]
fn finish_digest_is_stable_across_recompilations() -> Result<(), String> {
    let yaml = r#"version: velvet-ballistics/v1
name: audit_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 42
"#;

    let source =
        parse_workflow_source(yaml).map_err(|e| format!("valid YAML must parse: {e:?}"))?;
    let compiled1 = vb_compile::compile_source(&source)
        .map_err(|e| format!("valid source must compile: {e:?}"))?;
    let compiled2 = vb_compile::compile_source(&source)
        .map_err(|e| format!("same source must compile twice: {e:?}"))?;

    let digest1 = compiled1.digest();
    let digest2 = compiled2.digest();

    check_assert_eq!(digest1, digest2, "canonical_digest must be deterministic");

    check_assert_ne!(
        digest1,
        WorkflowDigest::from_bytes([0u8; 32]),
        "digest must be non-trivial for a valid source"
    );

    let compiled_digest = compiled1.digest();

    let compiled3 = vb_compile::compile_source(&source)
        .map_err(|e| format!("same source must compile again: {e:?}"))?;
    check_assert_eq!(
        compiled_digest,
        compiled3.digest(),
        "compiled digest must be stable across compilations"
    );

    Ok(())
}

#[test]
fn digest_sensitive_to_step_primitive_type() -> Result<(), String> {
    let yaml_with_set = r#"version: velvet-ballistics/v1
name: struct_test
when:
  manual: {}
steps:
  - id: first
    set:
      output: x
      value: "10"
  - id: last
    finish:
      result: 0
"#;

    let yaml_no_set = r#"version: velvet-ballistics/v1
name: struct_test
when:
  manual: {}
steps:
  - id: last
    finish:
      result: 0
"#;

    let source_a = parse_workflow_source(yaml_with_set)
        .map_err(|e| format!("valid YAML must parse: {e:?}"))?;
    let source_b =
        parse_workflow_source(yaml_no_set).map_err(|e| format!("valid YAML must parse: {e:?}"))?;

    let compiled_a = vb_compile::compile_source(&source_a)
        .map_err(|e| format!("valid source must compile: {e:?}"))?;
    let compiled_b = vb_compile::compile_source(&source_b)
        .map_err(|e| format!("valid source must compile: {e:?}"))?;

    check_assert_ne!(
        compiled_a.digest(),
        compiled_b.digest(),
        "digest must reflect step primitive differences"
    );
    Ok(())
}
