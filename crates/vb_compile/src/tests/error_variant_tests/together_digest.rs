#[test]
fn postcard_serialization_deterministic() -> Result<(), Box<dyn std::error::Error>> {
    use crate::compile_workflow;
    use crate::emit_compiled_artifact;

    let source = br#"version: velvet-ballistics/v1
name: test
when:
 manual: {}
steps:
 - id: done
   finish:
     result: 0
"#;

    let workflow = compile_workflow(source)?;

    let artifact1 = emit_compiled_artifact(&workflow)?;
    let artifact2 = emit_compiled_artifact(&workflow)?;
    let artifact3 = emit_compiled_artifact(&workflow)?;

    check_assert_eq!(
        artifact1.as_ref(),
        artifact2.as_ref(),
        "first and second serialization must match"
    );
    check_assert_eq!(
        artifact2.as_ref(),
        artifact3.as_ref(),
        "second and third serialization must match"
    );
    Ok(())
}

#[test]
fn test_empty_branch_steps_produces_deterministic_digest() -> Result<(), Box<dyn std::error::Error>>
{
    let yaml = "\
version: velvet-ballistics/v1
name: det-branch-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: branch-a
          steps:
            - id: set-a
              set:
                output: x
                value: \"1\"
        - label: branch-b
          steps:
            - id: set-b
              set:
                output: \"y\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";

    let source1 = crate::parse_workflow_source(yaml)?;
    let workflow1 = crate::compile_source(&source1)?;
    let digest1 = workflow1.digest();

    let source2 = crate::parse_workflow_source(yaml)?;
    let workflow2 = crate::compile_source(&source2)?;
    let digest2 = workflow2.digest();

    check_assert_eq!(
        digest1,
        digest2,
        "same source must produce same digest (determinism)"
    );

    let yaml_modified = "\
version: velvet-ballistics/v1
name: det-branch-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: branch-a
          steps:
            - id: set-a
              set:
                output: x
                value: \"1\"
        - label: branch-b
          steps:
            - id: set-b
              set:
                output: \"y\"
                value: \"99\"
  - id: done
    finish:
      result: 0
";
    let source_mod = crate::parse_workflow_source(yaml_modified)?;
    let workflow_mod = crate::compile_source(&source_mod)?;

    check_assert_ne!(
        workflow1.digest(),
        workflow_mod.digest(),
        "changing a branch sub-step value must change the digest"
    );
    Ok(())
}

#[test]
fn test_nested_together_produces_distinct_recursive_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let yaml_base = "\
version: velvet-ballistics/v1
name: nested-together
when:
  manual: {}
steps:
  - id: outer-fanout
    together:
      branches:
        - label: outer-a
          steps:
            - id: flat-set-1
              set:
                output: \"a\"
                value: \"1\"
        - label: outer-b
          steps:
            - id: flat-set-2
              set:
                output: \"b\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";

    let source_base = crate::parse_workflow_source(yaml_base)?;
    let workflow_base = crate::compile_source(&source_base)?;
    let digest_base = workflow_base.digest();

    let yaml_variant = "\
version: velvet-ballistics/v1
name: nested-together
when:
  manual: {}
steps:
  - id: outer-fanout
    together:
      branches:
        - label: outer-a
          steps:
            - id: flat-set-1
              set:
                output: \"a\"
                value: \"1\"
        - label: outer-b
          steps:
            - id: flat-set-2
              set:
                output: \"c\"
                value: \"3\"
  - id: done
    finish:
      result: 0
";

    let source_var = crate::parse_workflow_source(yaml_variant)?;
    let workflow_var = crate::compile_source(&source_var)?;

    check_assert_ne!(
        digest_base,
        workflow_var.digest(),
        "changing branch sub-step output must change digest"
    );

    let source_base2 = crate::parse_workflow_source(yaml_base)?;
    let workflow_base2 = crate::compile_source(&source_base2)?;
    check_assert_eq!(
        digest_base,
        workflow_base2.digest(),
        "same base source must produce same digest (nested test determinism)"
    );

    let yaml_reordered = "\
version: velvet-ballistics/v1
name: nested-together
when:
  manual: {}
steps:
  - id: outer-fanout
    together:
      branches:
        - label: outer-b
          steps:
            - id: flat-set-2
              set:
                output: \"b\"
                value: \"2\"
        - label: outer-a
          steps:
            - id: flat-set-1
              set:
                output: \"a\"
                value: \"1\"
  - id: done
    finish:
      result: 0
";

    let source_reordered = crate::parse_workflow_source(yaml_reordered)?;
    let workflow_reordered = crate::compile_source(&source_reordered)?;

    check_assert_ne!(
        digest_base,
        workflow_reordered.digest(),
        "reordered branches with different content per position must change digest"
    );
    Ok(())
}

#[test]
fn test_canonical_digest_is_idempotent_with_together() -> Result<(), Box<dyn std::error::Error>> {
    let yaml = "\
version: velvet-ballistics/v1
name: idempotent-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: branch-1
          steps:
            - id: set-val
              set:
                output: \"x\"
                value: \"42\"
        - label: branch-2
          steps:
            - id: set-val2
              set:
                output: \"z\"
                value: \"7\"
  - id: done
    finish:
      result: 0
";

    let source1 = crate::parse_workflow_source(yaml)?;
    let source2 = crate::parse_workflow_source(yaml)?;
    let source3 = crate::parse_workflow_source(yaml)?;

    let workflow1 = crate::compile_source(&source1)?;
    let workflow2 = crate::compile_source(&source2)?;
    let workflow3 = crate::compile_source(&source3)?;

    let digest1 = workflow1.digest();
    let digest2 = workflow2.digest();
    let digest3 = workflow3.digest();

    check_assert_eq!(digest1, digest2, "digest must be idempotent (call 1 vs 2)");
    check_assert_eq!(digest2, digest3, "digest must be idempotent (call 2 vs 3)");
    check_assert_eq!(digest1, digest3, "digest must be idempotent (call 1 vs 3)");
    Ok(())
}

#[test]
fn test_different_together_configurations_produce_different_digests()
-> Result<(), Box<dyn std::error::Error>> {
    let yaml_2_branch = "\
version: velvet-ballistics/v1
name: config-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: a
          steps:
            - id: set-a
              set:
                output: \"x\"
                value: \"1\"
        - label: b
          steps:
            - id: set-b
              set:
                output: \"z\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";
    let yaml_3_branch = "\
version: velvet-ballistics/v1
name: config-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: a
          steps:
            - id: set-a
              set:
                output: \"x\"
                value: \"1\"
        - label: b
          steps:
            - id: set-b
              set:
                output: \"z\"
                value: \"2\"
        - label: c
          steps:
            - id: set-c
              set:
                output: \"w\"
                value: \"3\"
  - id: done
    finish:
      result: 0
";

    let source_2 = crate::parse_workflow_source(yaml_2_branch)?;
    let source_3 = crate::parse_workflow_source(yaml_3_branch)?;
    let wf_2 = crate::compile_source(&source_2)?;
    let wf_3 = crate::compile_source(&source_3)?;

    check_assert_ne!(
        wf_2.digest(),
        wf_3.digest(),
        "different branch counts must produce different digests"
    );

    let yaml_label_a = "\
version: velvet-ballistics/v1
name: config-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: label-a
          steps:
            - id: set-x
              set:
                output: \"x\"
                value: \"1\"
        - label: common
          steps:
            - id: set-z
              set:
                output: \"z\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";
    let yaml_label_b = "\
version: velvet-ballistics/v1
name: config-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: label-b
          steps:
            - id: set-x
              set:
                output: \"x\"
                value: \"1\"
        - label: common
          steps:
            - id: set-z
              set:
                output: \"z\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";

    let source_la = crate::parse_workflow_source(yaml_label_a)?;
    let source_lb = crate::parse_workflow_source(yaml_label_b)?;
    let wf_la = crate::compile_source(&source_la)?;
    let wf_lb = crate::compile_source(&source_lb)?;

    check_assert_ne!(
        wf_la.digest(),
        wf_lb.digest(),
        "branch label changes alter source identity and compiled digest"
    );
    let mut parts_la = wf_la.to_parts();
    let mut parts_lb = wf_lb.to_parts();
    check_assert_ne!(
        parts_la.semantic_source_identity,
        parts_lb.semantic_source_identity,
        "branch label spelling must remain in source identity"
    );
    parts_la.semantic_source_identity = None;
    parts_lb.semantic_source_identity = None;
    parts_la.digest = vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]);
    parts_lb.digest = vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]);
    check_assert_eq!(
        parts_la,
        parts_lb,
        "consistent branch renames preserve exact numeric compiled IR"
    );
    check_condition!(
        matches!(
            (crate::canonical_digest(&source_la), crate::canonical_digest(&source_lb)),
            (Ok(a), Ok(b)) if a != b
        ),
        "canonical source identity preserves branch label spelling"
    );

    let yaml_id_a = "\
version: velvet-ballistics/v1
name: config-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: work
          steps:
            - id: sub-a
              set:
                output: \"x\"
                value: \"1\"
        - label: rest
          steps:
            - id: sub-b
              set:
                output: \"z\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";
    let yaml_id_b = "\
version: velvet-ballistics/v1
name: config-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: work
          steps:
            - id: sub-c
              set:
                output: \"x\"
                value: \"1\"
        - label: rest
          steps:
            - id: sub-d
              set:
                output: \"z\"
                value: \"2\"
  - id: done
    finish:
      result: 0
";

    let source_ida = crate::parse_workflow_source(yaml_id_a)?;
    let source_idb = crate::parse_workflow_source(yaml_id_b)?;
    let wf_ida = crate::compile_source(&source_ida)?;
    let wf_idb = crate::compile_source(&source_idb)?;

    check_assert_ne!(
        wf_ida.digest(),
        wf_idb.digest(),
        "sub-step ID changes alter source identity and compiled digest"
    );
    let mut parts_ida = wf_ida.to_parts();
    let mut parts_idb = wf_idb.to_parts();
    check_assert_ne!(
        parts_ida.semantic_source_identity,
        parts_idb.semantic_source_identity,
        "sub-step ID spelling must remain in source identity"
    );
    parts_ida.semantic_source_identity = None;
    parts_idb.semantic_source_identity = None;
    parts_ida.digest = vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]);
    parts_idb.digest = vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]);
    check_assert_eq!(
        parts_ida
            .step_names
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>(),
        [
            "fanout", "fanout", "sub-a", "fanout", "fanout", "sub-b", "fanout", "fanout", "done", "done"
        ]
    );
    check_assert_eq!(
        parts_idb
            .step_names
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&str>>(),
        [
            "fanout", "fanout", "sub-c", "fanout", "fanout", "sub-d", "fanout", "fanout", "done", "done"
        ]
    );
    parts_ida.step_names = Box::new([]);
    parts_idb.step_names = Box::new([]);
    check_assert_eq!(
        parts_ida,
        parts_idb,
        "consistent sub-step ID renames preserve exact numeric compiled IR"
    );
    check_condition!(
        matches!(
            (crate::canonical_digest(&source_ida), crate::canonical_digest(&source_idb)),
            (Ok(a), Ok(b)) if a != b
        ),
        "canonical source identity preserves sub-step ID spelling"
    );
    Ok(())
}

#[test]
fn test_canonical_primitive_name_together_returns_together()
-> Result<(), Box<dyn std::error::Error>> {
    let yaml = "\
version: velvet-ballistics/v1
name: name-test
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: branch-x
          steps:
            - id: set-x
              set:
                output: v
                value: \"1\"
        - label: branch-y
          steps:
            - id: set-y
              set:
                output: w
                value: \"2\"
  - id: done
    finish:
      result: 0
";

    let source = crate::parse_workflow_source(yaml)?;

    let steps = source.steps();
    check_assert_eq!(steps.len(), 2, "workflow should have 2 steps");
    check_condition!(
        matches!(
            steps.first().ok_or("missing first step")?.primitive,
            crate::StepPrimitive::Together { .. }
        ),
        "first step should be Together (parsed from 'together' key)"
    );

    let workflow = crate::compile_source(&source)?;

    let digest = workflow.digest();
    let raw = digest.as_bytes();
    let is_all_zero = raw.iter().all(|&b| b == 0);
    check_condition!(!is_all_zero, "digest must not be all zeros");

    let source2 = crate::parse_workflow_source(yaml)?;
    let workflow2 = crate::compile_source(&source2)?;
    check_assert_eq!(
        workflow.digest(),
        workflow2.digest(),
        "digest must be deterministic"
    );
    Ok(())
}
