#![forbid(unsafe_code)]

use super::*;
use crate::parse_workflow_source;
use crate::{ScalarValue, StepPrimitive};
use vb_core::WorkflowDigest;

fn finish_string(value: &str) -> StepPrimitive {
    StepPrimitive::Finish {
        result: ScalarValue::String(value.to_string()),
    }
}

fn finish_integer(value: i64) -> StepPrimitive {
    StepPrimitive::Finish {
        result: ScalarValue::Integer(value),
    }
}

fn hash_bytes(data: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for chunk in data {
        hasher.update(chunk);
    }
    hasher.finalize().into()
}

fn hash_primitive(primitive: &StepPrimitive) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    digest_step_primitive(&mut hasher, primitive).expect("valid test primitive");
    hasher.finalize().into()
}

fn digest_yaml(yaml: &str) -> WorkflowDigest {
    let source = parse_workflow_source(yaml).expect("valid YAML must parse");
    canonical_digest(&source).expect("valid test input")
}

#[test]
fn digest_step_primitive_finish_writes_finish_discriminator() {
    let primitive = finish_integer(42);

    let actual = hash_primitive(&primitive);

    let manual_no_discriminator = hash_bytes(&[&42_i64.to_le_bytes()]);

    assert_ne!(
        actual, manual_no_discriminator,
        "Finish discriminator must affect the digest"
    );

    let manual_with_discriminator =
        hash_bytes(&[b"finish", &[0x02], &[0x02], &42_i64.to_le_bytes()]);

    assert_eq!(
        actual, manual_with_discriminator,
        "Finish encoding must match manual b\"finish\" + type tag + tagged i64 bytes"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_string_result_as_utf8_bytes() {
    let primitive = finish_string("my_output");

    let actual = hash_primitive(&primitive);
    let value_bytes = b"my_output";
    let len = u32::try_from(value_bytes.len())
        .unwrap_or(u32::MAX)
        .to_le_bytes();
    let expected = hash_bytes(&[b"finish", &[0x01], &[0x01], &len, value_bytes]);

    assert_eq!(
        actual, expected,
        "Finish String result must hash b\"finish\" + type tag + tagged string bytes"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_empty_string() {
    let primitive = finish_string("");
    let actual = hash_primitive(&primitive);
    let len = u32::try_from(0).unwrap_or(u32::MAX).to_le_bytes();
    let expected = hash_bytes(&[b"finish", &[0x01], &[0x01], &len]);

    assert_eq!(
        actual, expected,
        "Finish String result empty string must produce valid hash"
    );

    let int_primitive = finish_integer(0);
    let int_hash = hash_primitive(&int_primitive);
    assert_ne!(
        actual, int_hash,
        "empty string must differ from Integer(0) encoding"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_unicode_string() {
    let primitive = finish_string("ré∑umé");

    let actual = hash_primitive(&primitive);
    let value_bytes = "ré∑umé".as_bytes();
    let len = u32::try_from(value_bytes.len())
        .unwrap_or(u32::MAX)
        .to_le_bytes();
    let expected = hash_bytes(&[b"finish", &[0x01], &[0x01], &len, value_bytes]);

    assert_eq!(
        actual, expected,
        "Finish String with unicode must hash tagged UTF-8 bytes"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_integer_result_as_le_bytes() {
    let primitive = finish_integer(42);

    let actual = hash_primitive(&primitive);
    let expected = hash_bytes(&[b"finish", &[0x02], &[0x02], &42_i64.to_le_bytes()]);

    assert_eq!(
        actual, expected,
        "Finish Integer result must hash b\"finish\" + type tag + tagged i64 LE bytes"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_integer_zero() {
    let primitive = finish_integer(0);

    let actual = hash_primitive(&primitive);
    let expected = hash_bytes(&[b"finish", &[0x02], &[0x02], &[0u8; 8]]);

    assert_eq!(
        actual, expected,
        "Finish Integer 0 must hash b\"finish\" + type tag + tagged [0u8; 8]"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_integer_negative() {
    let primitive = finish_integer(-1);

    let actual = hash_primitive(&primitive);
    let expected = hash_bytes(&[b"finish", &[0x02], &[0x02], &[0xFF_u8; 8]]);

    assert_eq!(
        actual, expected,
        "Finish Integer -1 must hash b\"finish\" + type tag + tagged [0xFF_u8; 8]"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_integer_min() {
    let primitive = finish_integer(i64::MIN);

    let actual = hash_primitive(&primitive);
    let expected = hash_bytes(&[b"finish", &[0x02], &[0x02], &i64::MIN.to_le_bytes()]);

    assert_eq!(
        actual, expected,
        "Finish Integer i64::MIN must produce correct hash"
    );
}

#[test]
fn digest_step_primitive_finish_encodes_integer_max() {
    let primitive = finish_integer(i64::MAX);

    let actual = hash_primitive(&primitive);
    let expected = hash_bytes(&[b"finish", &[0x02], &[0x02], &i64::MAX.to_le_bytes()]);

    assert_eq!(
        actual, expected,
        "Finish Integer i64::MAX must produce correct hash"
    );
}

#[test]
fn digest_step_primitive_finish_string_vs_integer_produce_different_encoding_bytes() {
    let string_prim = finish_string("42");
    let int_prim = finish_integer(42);

    let string_hash = hash_primitive(&string_prim);
    let int_hash = hash_primitive(&int_prim);

    assert_ne!(
        string_hash, int_hash,
        "Finish String and Integer encodings must differ even for same logical value"
    );
}

#[test]
fn digest_step_primitive_finish_string_and_integer_have_different_byte_lengths() {
    let string_prim = finish_string("42");
    let int_prim = finish_integer(42);

    let string_hash = hash_primitive(&string_prim);
    let int_hash = hash_primitive(&int_prim);

    assert_ne!(
        string_hash, int_hash,
        "String and Integer encodings must produce different hashes"
    );
}

#[test]
fn canonical_digest_is_deterministic_for_identical_source() {
    let yaml = r#"version: velvet-ballistics/v1
name: det_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 42
"#;
    let d1 = digest_yaml(yaml);
    let d2 = digest_yaml(yaml);

    assert_eq!(
        d1, d2,
        "canonical_digest must be deterministic for identical source"
    );
    let zero = WorkflowDigest::from_bytes([0u8; 32]);
    assert_ne!(
        d1, zero,
        "canonical_digest must produce non-zero output for valid input"
    );
}

#[test]
fn canonical_digest_sensitive_to_step_id() {
    let yaml_a = r#"version: velvet-ballistics/v1
name: step_id_test
when:
  manual: {}
steps:
  - id: first
    finish:
      result: 0
"#;
    let yaml_b = r#"version: velvet-ballistics/v1
name: step_id_test
when:
  manual: {}
steps:
  - id: second
    finish:
      result: 0
"#;
    let d1 = digest_yaml(yaml_a);
    let d2 = digest_yaml(yaml_b);

    assert_ne!(
        d1, d2,
        "different step IDs must produce different canonical digests"
    );
}

#[test]
fn canonical_digest_includes_version_field() {
    let yaml_v1 = r#"version: velvet-ballistics/v1
name: ver_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let yaml_v2 = r#"version: velvet-ballistics/v2
name: ver_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let d1 = digest_yaml(yaml_v1);
    let d2 = digest_yaml(yaml_v2);

    assert_ne!(
        d1, d2,
        "different version strings must produce different digests"
    );
}

#[test]
fn canonical_digest_includes_name_field() {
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
    let d1 = digest_yaml(yaml_a);
    let d2 = digest_yaml(yaml_b);

    assert_ne!(
        d1, d2,
        "different workflow names must produce different digests"
    );
}

#[test]
fn digest_step_primitive_finish_writes_unsupported_for_unknown_scalar_value() {
    let unsupported_hash = hash_bytes(&[b"finish", b"unsupported"]);

    let string_prim = finish_string("test_unsupported_check");
    let string_hash = hash_primitive(&string_prim);
    assert_ne!(
        string_hash, unsupported_hash,
        "String variant must NOT fall through to the `_` arm"
    );

    let int_prim = finish_integer(0);
    let int_hash = hash_primitive(&int_prim);
    assert_ne!(
        int_hash, unsupported_hash,
        "Integer variant must NOT fall through to the `_` arm"
    );
}

#[test]
fn canonical_digest_sensitive_to_trigger_type() {
    let yaml_manual = r#"version: velvet-ballistics/v1
name: trig_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let yaml_webhook = r#"version: velvet-ballistics/v1
name: trig_test
when:
  webhook: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let d_manual = digest_yaml(yaml_manual);
    let d_webhook = digest_yaml(yaml_webhook);

    assert_ne!(
        d_manual, d_webhook,
        "different trigger types must produce different digests"
    );
}

#[test]
fn canonical_digest_sensitive_to_schedule_param() {
    let yaml_a = r#"version: velvet-ballistics/v1
name: sched_test
when:
  schedule:
    cron: "0 0 * * *"
steps:
  - id: done
    finish:
      result: 0
"#;
    let yaml_b = r#"version: velvet-ballistics/v1
name: sched_test
when:
  schedule:
    cron: "0 12 * * *"
steps:
  - id: done
    finish:
      result: 0
"#;
    let d1 = digest_yaml(yaml_a);
    let d2 = digest_yaml(yaml_b);

    assert_ne!(
        d1, d2,
        "different schedule cron expressions must produce different digests"
    );
}

#[test]
fn canonical_digest_sensitive_to_finish_integer_value() {
    let yaml_0 = r#"version: velvet-ballistics/v1
name: int_sens
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let yaml_1 = r#"version: velvet-ballistics/v1
name: int_sens
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 1
"#;
    let d0 = digest_yaml(yaml_0);
    let d1 = digest_yaml(yaml_1);

    assert_ne!(
        d0, d1,
        "different Integer finish result values must produce different digests"
    );
}

#[test]
fn canonical_digest_sensitive_to_finish_string_value() {
    let yaml_a = r#"version: velvet-ballistics/v1
name: str_sens
when:
  manual: {}
steps:
  - id: set_up
    set:
      output: out_a
      value: "10"
  - id: done
    finish:
      result: "out_a"
"#;
    let yaml_b = r#"version: velvet-ballistics/v1
name: str_sens
when:
  manual: {}
steps:
  - id: set_up
    set:
      output: out_b
      value: "10"
  - id: done
    finish:
      result: "out_b"
"#;
    let da = digest_yaml(yaml_a);
    let db = digest_yaml(yaml_b);

    assert_ne!(
        da, db,
        "different String finish result values must produce different digests"
    );
}

#[test]
fn canonical_digest_sensitive_to_step_count() {
    let yaml_1step = r#"version: velvet-ballistics/v1
name: count_test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let yaml_2step = r#"version: velvet-ballistics/v1
name: count_test
when:
  manual: {}
steps:
  - id: first
    set:
      output: x
      value: "10"
  - id: done
    finish:
      result: 0
"#;
    let d1 = digest_yaml(yaml_1step);
    let d2 = digest_yaml(yaml_2step);

    assert_ne!(
        d1, d2,
        "different step counts must produce different digests"
    );
}

#[test]
fn canonical_digest_deterministic_for_multi_step_workflow() {
    let yaml = r#"version: velvet-ballistics/v1
name: multi_step_det
when:
  manual: {}
steps:
  - id: step_1
    set:
      output: a
      value: "10"
  - id: step_2
    set:
      output: b
      value: "20"
  - id: done
    finish:
      result: 42
"#;
    let d1 = digest_yaml(yaml);
    let d2 = digest_yaml(yaml);
    assert_eq!(d1, d2, "multi-step workflow digest must be deterministic");
}
