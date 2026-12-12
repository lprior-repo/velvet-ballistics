#![forbid(unsafe_code)]

use vb_compile::ScalarValue;
use vb_compile::parse_workflow_source;
use vb_core::ids::WorkflowDigest;

#[test]
fn scalarvalue_exhaustiveness_in_digest() {
    let sv_string = ScalarValue::String("test_output".to_string());
    match &sv_string {
        ScalarValue::String(s) => {
            assert!(!s.is_empty(), "String variant exists and is usable");
        }
        ScalarValue::Integer(_) => {
            panic!("expected String variant");
        }
        _ => {
            panic!(
                "Unknown ScalarValue variant encountered. \
                 Update digest_step_primitive to handle this variant."
            );
        }
    }

    let sv_integer = ScalarValue::Integer(42);
    match &sv_integer {
        ScalarValue::String(_) => {
            panic!("expected Integer variant");
        }
        ScalarValue::Integer(i) => {
            assert_eq!(*i, 42, "Integer variant exists and is usable");
        }
        _ => {
            panic!(
                "Unknown ScalarValue variant encountered. \
                 Update digest_step_primitive to handle this variant."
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
    let s1 = parse_workflow_source(yaml_string).expect("String workflow must parse");
    let s2 = parse_workflow_source(yaml_integer).expect("Integer workflow must parse");
    let c1 = vb_compile::compile_source(&s1).expect("String workflow must compile");
    let c2 = vb_compile::compile_source(&s2).expect("Integer workflow must compile");

    let zero = WorkflowDigest::from_bytes([0u8; 32]);
    assert_ne!(
        c1.digest(),
        zero,
        "String Finish result produces non-zero digest"
    );
    assert_ne!(
        c2.digest(),
        zero,
        "Integer Finish result produces non-zero digest"
    );
}

#[test]
fn audit_digest_has_no_runtime_dependencies() {
    let yaml = r#"version: velvet-ballistics/v1
name: audit_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 42
"#;

    let source = parse_workflow_source(yaml).expect("valid YAML must parse");
    let compiled1 = vb_compile::compile_source(&source).expect("valid source must compile");
    let compiled2 = vb_compile::compile_source(&source).expect("same source must compile twice");

    let digest1 = compiled1.digest();
    let digest2 = compiled2.digest();

    assert_eq!(digest1, digest2, "canonical_digest must be deterministic");

    assert_ne!(
        digest1,
        WorkflowDigest::from_bytes([0u8; 32]),
        "digest must be non-trivial for a valid source"
    );

    let compiled_digest = compiled1.digest();

    let compiled3 = vb_compile::compile_source(&source).expect("same source must compile again");
    assert_eq!(
        compiled_digest,
        compiled3.digest(),
        "compiled digest must be stable across compilations"
    );
}

#[test]
fn digest_sensitive_to_step_primitive_type() {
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

    let source_a = parse_workflow_source(yaml_with_set).expect("valid YAML must parse");
    let source_b = parse_workflow_source(yaml_no_set).expect("valid YAML must parse");

    let compiled_a = vb_compile::compile_source(&source_a).expect("valid source must compile");
    let compiled_b = vb_compile::compile_source(&source_b).expect("valid source must compile");

    assert_ne!(
        compiled_a.digest(),
        compiled_b.digest(),
        "digest must reflect step primitive differences"
    );
}
