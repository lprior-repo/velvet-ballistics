
#[test]
fn canonical_primitive_name_together_returns_together_direct() {
    use crate::mod_compile_lowering::canonical_primitive_name;
    use crate::{StepPrimitive, TogetherBranch};

    let together = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "main".into(),
            steps: vec![],
        }],
    };
    let name = canonical_primitive_name(&together).expect("known variant");
    assert_eq!(
        name, "together",
        "canonical_primitive_name(Together) must return 'together', not 'parallel'"
    );
}


#[test]
fn canonical_primitive_name_returns_correct_names_for_all_variants() {
    use crate::mod_compile_lowering::canonical_primitive_name;
    use crate::{ChooseBranch, ScalarValue, StepPrimitive, TogetherBranch};

    let cases: Vec<(StepPrimitive, &'static str)> = vec![
        (
            StepPrimitive::Set {
                output: "x".into(),
                value: "1".into(),
            },
            "set",
        ),
        (
            StepPrimitive::Save {
                value: ScalarValue::String("x".into()),
            },
            "save",
        ),
        (
            StepPrimitive::Do {
                action: "act".into(),
                input: "in".into(),
            },
            "do",
        ),
        (
            StepPrimitive::Choose {
                branches: vec![ChooseBranch {
                    when: "true".into(),
                    steps: vec![],
                }],
                otherwise: None.into(),
            },
            "choose",
        ),
        (
            StepPrimitive::ForEach {
                variable: "item".into(),
                input: "items".into(),
                at_once: None,
                body: vec![],
            },
            "for_each",
        ),
        (
            StepPrimitive::Together {
                branches: vec![TogetherBranch {
                    label: "a".into(),
                    steps: vec![],
                }],
            },
            "together",
        ),
        (
            StepPrimitive::Collect {
                variable: "p".into(),
                source: "src".into(),
                pages: None,
                items: None,
                body: vec![],
            },
            "collect",
        ),
        (
            StepPrimitive::Aggregate {
                variable: "acc".into(),
                input: "list".into(),
                initial: "0".into(),
                body: vec![],
            },
            "reduce",
        ),
        (
            StepPrimitive::Repeat {
                max_attempts: 3,
                body: vec![],
            },
            "repeat",
        ),
        (
            StepPrimitive::Wait {
                event: None,
                timeout: None,
            },
            "wait",
        ),
        (
            StepPrimitive::Ask {
                prompt: "?".into(),
                timeout: None,
            },
            "ask",
        ),
        (
            StepPrimitive::Finish {
                result: ScalarValue::Integer(0),
            },
            "finish",
        ),
    ];

    for (primitive, expected_name) in &cases {
        let name = canonical_primitive_name(primitive).expect("known variant");
        assert_eq!(
            name, *expected_name,
            "canonical_primitive_name({expected_name}) should return \"{expected_name}\""
        );
    }
}


#[test]
fn test_single_branch_together_produces_deterministic_digest() {
    let yaml = "\
version: velvet-ballistics/v1
name: single-branch-together
when:
  manual: {}
steps:
  - id: fanout
    together:
      branches:
        - label: sole-branch
          steps:
            - id: set-val
              set:
                output: \"x\"
                value: \"1\"
  - id: done
    finish:
      result: 0
";

    let source = crate::parse_workflow_source(yaml).expect("single-branch parse");
    let workflow = crate::compile_source(&source).expect("single-branch compile");

    let digest = workflow.digest();
    let is_all_zero = digest.as_bytes().iter().all(|&b| b == 0);
    assert!(
        !is_all_zero,
        "single-branch together digest must not be all zeros"
    );

    let source2 = crate::parse_workflow_source(yaml).expect("parse 2");
    let workflow2 = crate::compile_source(&source2).expect("compile 2");
    assert_eq!(
        digest,
        workflow2.digest(),
        "single-branch together digest must be deterministic"
    );
}


#[test]
fn test_many_branch_together_produces_deterministic_digest() {
    let mut yaml = String::from(
        "version: velvet-ballistics/v1\nname: many-branch-test\nwhen:\n  manual: {}\nsteps:\n  - id: fanout\n    together:\n      branches:\n",
    );
    for i in 0..10 {
        yaml.push_str(&format!(
            "        - label: branch-{i}\n          steps:\n            - id: set-{i}\n              set:\n                output: \"o{i}\"\n                value: \"{i}\"\n"
        ));
    }
    yaml.push_str("  - id: done\n    finish:\n      result: 0\n");

    let source = crate::parse_workflow_source(&yaml).expect("many-branch parse");
    let workflow = crate::compile_source(&source).expect("many-branch compile");

    let digest = workflow.digest();
    let is_all_zero = digest.as_bytes().iter().all(|&b| b == 0);
    assert!(
        !is_all_zero,
        "many-branch (10) together digest must not be all zeros"
    );

    let source2 = crate::parse_workflow_source(&yaml).expect("parse 2");
    let workflow2 = crate::compile_source(&source2).expect("compile 2");
    assert_eq!(
        digest,
        workflow2.digest(),
        "many-branch together digest must be deterministic"
    );
}


#[test]
fn test_empty_sub_steps_within_together_branch_produces_deterministic_digest() {
    use crate::mod_compile_lowering::digest_step_primitive;
    use crate::{StepPrimitive, TogetherBranch};
    use vb_core::WorkflowDigest;

    let together = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "empty-branch".into(),
            steps: vec![],
        }],
    };

    let mut hasher1 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher1, &together).expect("test: branch count within u16");
    let digest1 = WorkflowDigest::from_bytes(hasher1.finalize().into());

    let is_all_zero = digest1.as_bytes().iter().all(|&b| b == 0);
    assert!(
        !is_all_zero,
        "digest for empty branch must not be all zeros"
    );

    let mut hasher2 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher2, &together).expect("test: branch count within u16");
    let digest2 = WorkflowDigest::from_bytes(hasher2.finalize().into());
    assert_eq!(
        digest1, digest2,
        "empty-branch digest must be deterministic"
    );
}


#[test]
fn test_zero_branch_together_produces_deterministic_digest() {
    use crate::StepPrimitive;
    use crate::mod_compile_lowering::digest_step_primitive;
    use vb_core::WorkflowDigest;

    let together = StepPrimitive::Together {
        branches: vec![],
    };

    let mut hasher1 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher1, &together).expect("test: branch count within u16");
    let digest1 = WorkflowDigest::from_bytes(hasher1.finalize().into());

    let is_all_zero = digest1.as_bytes().iter().all(|&b| b == 0);
    assert!(
        !is_all_zero,
        "digest for zero-branch together must not be all zeros"
    );

    let mut hasher2 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher2, &together).expect("test: branch count within u16");
    let digest2 = WorkflowDigest::from_bytes(hasher2.finalize().into());
    assert_eq!(digest1, digest2, "zero-branch digest must be deterministic");

    let single = StepPrimitive::Together {
        branches: vec![crate::TogetherBranch {
            label: "solo".into(),
            steps: vec![],
        }],
    };
    let mut hasher3 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher3, &single).expect("test: branch count within u16");
    let digest3 = WorkflowDigest::from_bytes(hasher3.finalize().into());
    assert_ne!(
        digest1, digest3,
        "zero-branch and single-branch digests must differ (branch count changed)"
    );
}


#[test]
fn test_digest_step_primitive_with_for_each_sub_step_produces_deterministic_digest() {
    use crate::mod_compile_lowering::digest_step_primitive;
    use crate::{StepAst, StepPrimitive, TogetherBranch};
    use vb_core::WorkflowDigest;

    let foreach_sub_step = StepAst {
        id: "inner-foreach".into(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "item".into(),
            input: "0".into(),
            at_once: Some(1),
            body: vec![],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let together = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "loop-branch".into(),
            steps: vec![foreach_sub_step],
        }],
    };

    let mut hasher1 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher1, &together).expect("test: branch count within u16");
    let digest1 = WorkflowDigest::from_bytes(hasher1.finalize().into());

    let is_all_zero = digest1.as_bytes().iter().all(|&b| b == 0);
    assert!(!is_all_zero, "foreach-sub digest must not be all zeros");

    let mut hasher2 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher2, &together).expect("test: branch count within u16");
    let digest2 = WorkflowDigest::from_bytes(hasher2.finalize().into());
    assert_eq!(digest1, digest2, "foreach-sub digest must be deterministic");

    let foreach_sub_diff_id = StepAst {
        id: "different-foreach-id".into(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "item".into(),
            input: "0".into(),
            at_once: Some(1),
            body: vec![],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let together_diff_id = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "loop-branch".into(),
            steps: vec![foreach_sub_diff_id],
        }],
    };
    let mut hasher3 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher3, &together_diff_id).expect("test: branch count within u16");
    let digest3 = WorkflowDigest::from_bytes(hasher3.finalize().into());
    assert_ne!(
        digest1, digest3,
        "different foreach sub-step ID must produce different digest"
    );

    let set_sub_step = StepAst {
        id: "inner-foreach".into(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".into(),
            value: "1".into(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let together_set = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "loop-branch".into(),
            steps: vec![set_sub_step],
        }],
    };
    let mut hasher4 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher4, &together_set).expect("test: branch count within u16");
    let digest4 = WorkflowDigest::from_bytes(hasher4.finalize().into());
    assert_ne!(
        digest1, digest4,
        "ForEach vs Set sub-step must produce different digests (different primitive hash)"
    );
}


#[test]
fn test_digest_step_primitive_other_arm_produces_deterministic_digest() {
    use crate::mod_compile_lowering::digest_step_primitive;
    use crate::{ChooseBranch, ScalarValue, StepPrimitive};
    use vb_core::WorkflowDigest;

    let other_variants: Vec<(&str, StepPrimitive)> = vec![
        (
            "do",
            StepPrimitive::Do {
                action: "act".into(),
                input: "in".into(),
            },
        ),
        (
            "choose",
            StepPrimitive::Choose {
                branches: vec![ChooseBranch {
                    when: "true".into(),
                    steps: vec![],
                }],
                otherwise: None.into(),
            },
        ),
        (
            "for_each",
            StepPrimitive::ForEach {
                variable: "item".into(),
                input: "items".into(),
                at_once: None,
                body: vec![],
            },
        ),
        (
            "collect",
            StepPrimitive::Collect {
                variable: "p".into(),
                source: "src".into(),
                pages: None,
                items: None,
                body: vec![],
            },
        ),
        (
            "aggregate",
            StepPrimitive::Aggregate {
                variable: "acc".into(),
                input: "list".into(),
                initial: "0".into(),
                body: vec![],
            },
        ),
        (
            "repeat",
            StepPrimitive::Repeat {
                max_attempts: 3,
                body: vec![],
            },
        ),
        (
            "wait",
            StepPrimitive::Wait {
                event: None,
                timeout: None,
            },
        ),
        (
            "ask",
            StepPrimitive::Ask {
                prompt: "?".into(),
                timeout: None,
            },
        ),
        (
            "save",
            StepPrimitive::Save {
                value: ScalarValue::String("val".into()),
            },
        ),
    ];

    for (name, primitive) in &other_variants {
        let mut hasher = blake3::Hasher::new();
        digest_step_primitive(&mut hasher, primitive).expect("test: branch count within u16");
        let digest = WorkflowDigest::from_bytes(hasher.finalize().into());

        let is_all_zero = digest.as_bytes().iter().all(|&b| b == 0);
        assert!(
            !is_all_zero,
            "digest_step_primitive other arm for '{name}' must produce non-zero digest"
        );

        let mut hasher2 = blake3::Hasher::new();
        digest_step_primitive(&mut hasher2, primitive).expect("test: branch count within u16");
        let digest2 = WorkflowDigest::from_bytes(hasher2.finalize().into());
        assert_eq!(
            digest, digest2,
            "digest_step_primitive other arm for '{name}' must be deterministic"
        );
    }

    let mut digests_seen: Vec<WorkflowDigest> = Vec::new();
    for (_name, primitive) in &other_variants {
        let mut hasher = blake3::Hasher::new();
        digest_step_primitive(&mut hasher, primitive).expect("test: branch count within u16");
        let digest = WorkflowDigest::from_bytes(hasher.finalize().into());
        for seen in &digests_seen {
            assert_ne!(
                digest, *seen,
                "different other-arm primitives must produce different digests"
            );
        }
        digests_seen.push(digest);
    }
}


#[test]
fn test_digest_sub_step_produces_deterministic_nonzero_digest() {
    use crate::mod_compile_lowering::digest_step_primitive;
    use crate::{StepAst, StepPrimitive, TogetherBranch};
    use vb_core::WorkflowDigest;

    let base_sub_step = StepAst {
        id: "inner-set".into(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".into(),
            value: "42".into(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let together = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "b1".into(),
            steps: vec![base_sub_step.clone()],
        }],
    };

    let mut hasher1 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher1, &together).expect("test: branch count within u16");
    let digest1 = WorkflowDigest::from_bytes(hasher1.finalize().into());

    let is_all_zero = digest1.as_bytes().iter().all(|&b| b == 0);
    assert!(
        !is_all_zero,
        "digest including sub-step must not be all zeros"
    );

    let mut hasher2 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher2, &together).expect("test: branch count within u16");
    let digest2 = WorkflowDigest::from_bytes(hasher2.finalize().into());
    assert_eq!(
        digest1, digest2,
        "digest including sub-step must be deterministic"
    );

    let sub_step_diff_id = StepAst {
        id: "different-id".into(),
        ..base_sub_step.clone()
    };
    let together_diff = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "b1".into(),
            steps: vec![sub_step_diff_id],
        }],
    };
    let mut hasher3 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher3, &together_diff).expect("test: branch count within u16");
    let digest3 = WorkflowDigest::from_bytes(hasher3.finalize().into());
    assert_ne!(
        digest1, digest3,
        "different sub-step ID must produce different digest (digest_sub_step hashes id)"
    );

    let sub_step_diff_val = StepAst {
        primitive: StepPrimitive::Set {
            output: "x".into(),
            value: "99".into(),
        },
        ..base_sub_step.clone()
    };
    let together_diff_val = StepPrimitive::Together {
        branches: vec![TogetherBranch {
            label: "b1".into(),
            steps: vec![sub_step_diff_val],
        }],
    };
    let mut hasher4 = blake3::Hasher::new();
    digest_step_primitive(&mut hasher4, &together_diff_val).expect("test: branch count within u16");
    let digest4 = WorkflowDigest::from_bytes(hasher4.finalize().into());
    assert_ne!(
        digest1, digest4,
        "different sub-step value must produce different digest (digest_sub_step hashes primitive)"
    );
}
