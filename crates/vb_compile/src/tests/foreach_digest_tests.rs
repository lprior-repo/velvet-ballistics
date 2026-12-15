use crate::{ScalarValue, StepAst, StepPrimitive, TriggerAst, WorkflowSource, WorkflowSourceParts};
use crate::{canonical_digest_part05, digest_step_primitive_part05};

fn foreach_step(
    variable: &str,
    input: &str,
    at_once: Option<u32>,
    body: Vec<StepAst>,
) -> StepPrimitive {
    StepPrimitive::ForEach {
        variable: variable.to_string(),
        input: input.to_string(),
        at_once,
        body,
    }
}

fn set_body_step(id: &str, output: &str, value: &str) -> StepAst {
    StepAst {
        id: id.to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: output.to_string(),
            value: value.to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}

fn finish_body_step(id: &str, result: i64) -> StepAst {
    StepAst {
        id: id.to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::Integer(result),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}

fn foreach_workflow(
    variable: String,
    input: String,
    at_once: Option<u32>,
    body: Vec<StepAst>,
) -> WorkflowSource {
    let steps = vec![StepAst {
        id: "step1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable,
            input,
            at_once,
            body,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps,
        result: None,
        examples: vec![],
    })
}

fn step_digest_bytes(primitive: &StepPrimitive) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let mut hasher = blake3::Hasher::new();
    digest_step_primitive_part05(&mut hasher, primitive)?;
    Ok(*hasher.finalize().as_bytes())
}

fn name_only_bytes(s: &str) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(s.as_bytes());
    *hasher.finalize().as_bytes()
}

#[test]
fn foreach_at_once_none_some1_produces_identical_step_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "42")];
    let step_none = foreach_step("item", "items", None, body.clone());
    let step_some1 = foreach_step("item", "items", Some(1), body);

    let digest_none = step_digest_bytes(&step_none)?;
    let digest_some1 = step_digest_bytes(&step_some1)?;

    check_assert_eq!(
        digest_none,
        digest_some1,
        "at_once=None and at_once=Some(1) lower to limit=1 and must share a digest"
    );
    Ok(())
}

#[test]
fn foreach_at_once_none_some1_produces_identical_workflow_digest() {
    let body = vec![set_body_step("s1", "x", "42")];
    let source_none = foreach_workflow("item".to_string(), "items".to_string(), None, body.clone());
    let source_some1 = foreach_workflow("item".to_string(), "items".to_string(), Some(1), body);

    let digest_none = canonical_digest_part05(&source_none);
    let digest_some1 = canonical_digest_part05(&source_some1);

    assert_eq!(
        digest_none, digest_some1,
        "at_once=None and at_once=Some(1) must produce identical workflow digests"
    );
}

#[test]
fn foreach_at_once_none_produces_different_step_digest_than_some0()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "42")];
    let step_none = foreach_step("item", "items", None, body.clone());
    let step_some0 = foreach_step("item", "items", Some(0), body);

    let digest_none = step_digest_bytes(&step_none)?;
    let digest_some0 = step_digest_bytes(&step_some0)?;

    check_assert_ne!(
        digest_none,
        digest_some0,
        "at_once=None (→1u32) and at_once=Some(0) (→0u32) must produce different step digests"
    );
    Ok(())
}

#[test]
fn foreach_at_once_some1_produces_different_step_digest_than_some0()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "42")];
    let step_some1 = foreach_step("item", "items", Some(1), body.clone());
    let step_some0 = foreach_step("item", "items", Some(0), body);

    let digest_some1 = step_digest_bytes(&step_some1)?;
    let digest_some0 = step_digest_bytes(&step_some0)?;

    check_assert_ne!(
        digest_some1,
        digest_some0,
        "at_once=Some(1) and at_once=Some(0) must produce different step digests"
    );
    Ok(())
}

#[test]
fn foreach_step_digest_contains_more_than_just_primitive_name()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "value")];
    let foreach = foreach_step("item", "items", Some(3), body);

    let foreach_digest = step_digest_bytes(&foreach)?;
    let name_only_digest = name_only_bytes("for_each");

    check_assert_ne!(
        foreach_digest,
        name_only_digest,
        "ForEach digest must differ from name-only 'for_each' hash (catch-all test)"
    );
    Ok(())
}

#[test]
fn foreach_arm_produces_distinct_bytes_from_same_body_size_set()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "value")];
    let foreach = foreach_step("item", "items", Some(3), body);
    let set = StepPrimitive::Set {
        output: "x".to_string(),
        value: "value".to_string(),
    };

    let foreach_digest = step_digest_bytes(&foreach)?;
    let set_digest = step_digest_bytes(&set)?;

    check_assert_ne!(
        foreach_digest,
        set_digest,
        "ForEach digest must differ from equivalent Set digest (arm specificity)"
    );
    Ok(())
}

#[test]
fn foreach_empty_body_produces_deterministic_step_digest() -> Result<(), Box<dyn std::error::Error>>
{
    let empty_body: Vec<StepAst> = vec![];
    let foreach = foreach_step("x", "items", None, empty_body);

    let d1 = step_digest_bytes(&foreach)?;
    let d2 = step_digest_bytes(&foreach)?;

    check_assert_eq!(
        d1,
        d2,
        "Empty-body ForEach must produce deterministic digests across calls"
    );
    Ok(())
}

#[test]
fn foreach_empty_body_digest_differs_from_nonempty_body_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let empty_step = foreach_step("x", "items", None, vec![]);
    let nonempty_step = foreach_step("x", "items", None, vec![set_body_step("s1", "x", "42")]);

    let empty_digest = step_digest_bytes(&empty_step)?;
    let nonempty_digest = step_digest_bytes(&nonempty_step)?;

    check_assert_ne!(
        empty_digest,
        nonempty_digest,
        "Empty-body ForEach digest must differ from non-empty body ForEach digest"
    );
    Ok(())
}

#[test]
fn foreach_empty_body_workflow_digest_is_deterministic() {
    let source = foreach_workflow("x".to_string(), "items".to_string(), None, vec![]);

    let d1 = canonical_digest_part05(&source);
    let d2 = canonical_digest_part05(&source);

    assert_eq!(
        d1, d2,
        "Empty-body ForEach workflow digest must be deterministic"
    );
}

#[test]
fn foreach_body_step_id_variation_changes_step_digest() -> Result<(), Box<dyn std::error::Error>> {
    let body_a = vec![set_body_step("step_a", "x", "1")];
    let body_b = vec![set_body_step("step_b", "x", "1")];
    let foreach_a = foreach_step("item", "items", None, body_a);
    let foreach_b = foreach_step("item", "items", None, body_b);

    let digest_a = step_digest_bytes(&foreach_a)?;
    let digest_b = step_digest_bytes(&foreach_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "Changing body step ID must change the ForEach digest"
    );
    Ok(())
}

#[test]
fn foreach_body_step_id_variation_changes_workflow_digest() {
    let body_a = vec![set_body_step("alpha", "x", "1")];
    let body_b = vec![set_body_step("beta", "x", "1")];
    let source_a = foreach_workflow("item".to_string(), "items".to_string(), None, body_a);
    let source_b = foreach_workflow("item".to_string(), "items".to_string(), None, body_b);

    let digest_a = canonical_digest_part05(&source_a);
    let digest_b = canonical_digest_part05(&source_b);

    assert_ne!(
        digest_a, digest_b,
        "Changing body step ID must change the workflow-level digest"
    );
}

#[test]
fn foreach_at_once_zero_step_digest_differs_from_none() -> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "1")];
    let step_zero = foreach_step("item", "items", Some(0), body.clone());
    let step_none = foreach_step("item", "items", None, body);

    let digest_zero = step_digest_bytes(&step_zero)?;
    let digest_none = step_digest_bytes(&step_none)?;

    check_assert_ne!(
        digest_zero,
        digest_none,
        "at_once=Some(0) must produce different digest than at_once=None"
    );
    Ok(())
}

#[test]
fn foreach_at_once_zero_step_digest_differs_from_some1() -> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "1")];
    let step_zero = foreach_step("item", "items", Some(0), body.clone());
    let step_one = foreach_step("item", "items", Some(1), body);

    let digest_zero = step_digest_bytes(&step_zero)?;
    let digest_one = step_digest_bytes(&step_one)?;

    check_assert_ne!(
        digest_zero,
        digest_one,
        "at_once=Some(0) must produce different digest than at_once=Some(1)"
    );
    Ok(())
}

#[test]
fn foreach_at_once_max_boundary_produces_distinct_step_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "1")];
    let step_max = foreach_step("item", "items", Some(u32::MAX), body.clone());
    let step_none = foreach_step("item", "items", None, body);

    let digest_max = step_digest_bytes(&step_max)?;
    let digest_none = step_digest_bytes(&step_none)?;

    check_assert_ne!(
        digest_max,
        digest_none,
        "at_once=Some(u32::MAX) must produce different digest than at_once=None"
    );
    Ok(())
}

#[test]
fn foreach_at_once_max_vs_one_produces_distinct_step_digests()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "1")];
    let step_max = foreach_step("item", "items", Some(u32::MAX), body.clone());
    let step_one = foreach_step("item", "items", Some(1), body);

    let digest_max = step_digest_bytes(&step_max)?;
    let digest_one = step_digest_bytes(&step_one)?;

    check_assert_ne!(
        digest_max,
        digest_one,
        "at_once=Some(u32::MAX) must produce different digest than at_once=Some(1)"
    );
    Ok(())
}

#[test]
fn foreach_empty_variable_produces_deterministic_step_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let foreach = foreach_step("", "items", None, vec![]);

    let d1 = step_digest_bytes(&foreach)?;
    let d2 = step_digest_bytes(&foreach)?;

    check_assert_eq!(
        d1,
        d2,
        "ForEach with empty variable must produce deterministic digests"
    );
    Ok(())
}

#[test]
fn foreach_empty_variable_differs_from_nonempty_variable() -> Result<(), Box<dyn std::error::Error>>
{
    let step_empty = foreach_step("", "items", None, vec![]);
    let step_nonempty = foreach_step("item", "items", None, vec![]);

    let digest_empty = step_digest_bytes(&step_empty)?;
    let digest_nonempty = step_digest_bytes(&step_nonempty)?;

    check_assert_ne!(
        digest_empty,
        digest_nonempty,
        "ForEach with empty variable must produce different digest than non-empty variable"
    );
    Ok(())
}

#[test]
fn foreach_non_ascii_variable_produces_deterministic_step_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let foreach = foreach_step("café", "items", None, vec![]);

    let d1 = step_digest_bytes(&foreach)?;
    let d2 = step_digest_bytes(&foreach)?;

    check_assert_eq!(
        d1,
        d2,
        "ForEach with non-ASCII variable must produce deterministic digests"
    );
    Ok(())
}

#[test]
fn foreach_non_ascii_variable_differs_from_ascii_variable() -> Result<(), Box<dyn std::error::Error>>
{
    let step_accent = foreach_step("café", "items", None, vec![]);
    let step_ascii = foreach_step("cafe", "items", None, vec![]);

    let digest_accent = step_digest_bytes(&step_accent)?;
    let digest_ascii = step_digest_bytes(&step_ascii)?;

    check_assert_ne!(
        digest_accent,
        digest_ascii,
        "ForEach with non-ASCII variable must produce different digest than ASCII variant"
    );
    Ok(())
}

#[test]
fn foreach_body_set_vs_finish_produces_different_step_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let body_set = vec![set_body_step("s1", "x", "1")];
    let body_finish = vec![finish_body_step("s1", 42)];
    let foreach_set = foreach_step("item", "items", None, body_set);
    let foreach_finish = foreach_step("item", "items", None, body_finish);

    let digest_set = step_digest_bytes(&foreach_set)?;
    let digest_finish = step_digest_bytes(&foreach_finish)?;

    check_assert_ne!(
        digest_set,
        digest_finish,
        "ForEach with Set body must produce different digest than ForEach with Finish body"
    );
    Ok(())
}

#[test]
fn foreach_body_set_output_variation_changes_step_digest() -> Result<(), Box<dyn std::error::Error>>
{
    let body_a = vec![set_body_step("s1", "alpha", "value")];
    let body_b = vec![set_body_step("s1", "beta", "value")];
    let foreach_a = foreach_step("item", "items", None, body_a);
    let foreach_b = foreach_step("item", "items", None, body_b);

    let digest_a = step_digest_bytes(&foreach_a)?;
    let digest_b = step_digest_bytes(&foreach_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "Changing body Set.output must change the ForEach digest"
    );
    Ok(())
}

#[test]
fn foreach_input_variation_changes_step_digest() -> Result<(), Box<dyn std::error::Error>> {
    let step_items = foreach_step("item", "items_list", None, vec![]);
    let step_other = foreach_step("item", "other_list", None, vec![]);

    let digest_items = step_digest_bytes(&step_items)?;
    let digest_other = step_digest_bytes(&step_other)?;

    check_assert_ne!(
        digest_items,
        digest_other,
        "Changing ForEach.input must change the step digest"
    );
    Ok(())
}

#[test]
fn foreach_variable_variation_changes_step_digest() -> Result<(), Box<dyn std::error::Error>> {
    let step_x = foreach_step("x", "items", None, vec![]);
    let step_y = foreach_step("y", "items", None, vec![]);

    let digest_x = step_digest_bytes(&step_x)?;
    let digest_y = step_digest_bytes(&step_y)?;

    check_assert_ne!(
        digest_x,
        digest_y,
        "Changing ForEach.variable must change the step digest"
    );
    Ok(())
}

#[test]
fn foreach_step_digest_is_deterministic_across_multiple_calls()
-> Result<(), Box<dyn std::error::Error>> {
    let body = vec![set_body_step("s1", "x", "42"), finish_body_step("s2", 0)];
    let foreach = foreach_step("item", "items", Some(5), body);

    let digests: Vec<[u8; 32]> = (0..5)
        .map(|_| step_digest_bytes(&foreach))
        .collect::<Result<_, _>>()?;

    let first = *digests.first().ok_or("missing digest")?;
    for (i, d) in digests.iter().enumerate().skip(1) {
        check_assert_eq!(
            first,
            *d,
            "Call {} produced different step digest than call 1",
            i.saturating_add(1)
        );
    }
    Ok(())
}

#[test]
fn foreach_all_fields_contribute_to_step_digest() -> Result<(), Box<dyn std::error::Error>> {
    let body_base = vec![set_body_step("s1", "x", "1")];
    let body_diff = vec![set_body_step("s1", "x", "999")];

    let base = foreach_step("item", "items", None, body_base);

    let var_diff = foreach_step("other", "items", None, vec![set_body_step("s1", "x", "1")]);
    let inp_diff = foreach_step(
        "item",
        "other_list",
        None,
        vec![set_body_step("s1", "x", "1")],
    );
    let ato_diff = foreach_step(
        "item",
        "items",
        Some(7),
        vec![set_body_step("s1", "x", "1")],
    );
    let bdy_diff = foreach_step("item", "items", None, body_diff);

    let base_digest = step_digest_bytes(&base)?;

    let var_digest = step_digest_bytes(&var_diff)?;
    let inp_digest = step_digest_bytes(&inp_diff)?;
    let ato_digest = step_digest_bytes(&ato_diff)?;
    let bdy_digest = step_digest_bytes(&bdy_diff)?;

    check_assert_ne!(base_digest, var_digest, "Variable field must change digest");
    check_assert_ne!(base_digest, inp_digest, "Input field must change digest");
    check_assert_ne!(base_digest, ato_digest, "at_once field must change digest");
    check_assert_ne!(base_digest, bdy_digest, "Body field must change digest");
    Ok(())
}

#[test]
fn foreach_body_step_count_changes_step_digest() -> Result<(), Box<dyn std::error::Error>> {
    let body_1 = vec![set_body_step("s1", "x", "1")];
    let body_2 = vec![set_body_step("s1", "x", "1"), set_body_step("s2", "y", "2")];
    let step_1 = foreach_step("item", "items", None, body_1);
    let step_2 = foreach_step("item", "items", None, body_2);

    let digest_1 = step_digest_bytes(&step_1)?;
    let digest_2 = step_digest_bytes(&step_2)?;

    check_assert_ne!(
        digest_1,
        digest_2,
        "Different body step counts must produce different digests"
    );
    Ok(())
}

#[test]
fn foreach_body_step_order_changes_step_digest() -> Result<(), Box<dyn std::error::Error>> {
    let body_ab = vec![set_body_step("a", "x", "1"), finish_body_step("b", 2)];
    let body_ba = vec![finish_body_step("b", 2), set_body_step("a", "x", "1")];
    let step_ab = foreach_step("item", "items", None, body_ab);
    let step_ba = foreach_step("item", "items", None, body_ba);

    let digest_ab = step_digest_bytes(&step_ab)?;
    let digest_ba = step_digest_bytes(&step_ba)?;

    check_assert_ne!(
        digest_ab,
        digest_ba,
        "Different body step order must produce different digests"
    );
    Ok(())
}

#[test]
fn foreach_variable_containing_colon_does_not_cause_delimiter_collision()
-> Result<(), Box<dyn std::error::Error>> {
    let step_with_colon = foreach_step("var:iable", "items", None, vec![]);
    let step_no_colon = foreach_step("variable", "items", None, vec![]);

    let digest_with = step_digest_bytes(&step_with_colon)?;
    let digest_without = step_digest_bytes(&step_no_colon)?;

    check_assert_ne!(
        digest_with,
        digest_without,
        "Variable containing ':' must produce digest distinct from similar variable without ':'"
    );
    Ok(())
}

#[test]
fn foreach_step_position_changes_workflow_digest() {
    let foreach_step = StepAst {
        id: "fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "x".to_string(),
            input: "items".to_string(),
            at_once: None,
            body: vec![],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let set_step = StepAst {
        id: "s1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".to_string(),
            value: "1".to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };

    let source_fe_first = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![foreach_step.clone(), set_step.clone()],
        result: None,
        examples: vec![],
    });
    let source_fe_last = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![set_step, foreach_step],
        result: None,
        examples: vec![],
    });

    let digest_first = canonical_digest_part05(&source_fe_first);
    let digest_last = canonical_digest_part05(&source_fe_last);

    assert_ne!(
        digest_first, digest_last,
        "ForEach step position (first vs last) must produce different workflow digests"
    );
}

#[test]
fn foreach_nested_body_content_changes_workflow_digest() {
    let inner_a = StepAst {
        id: "inner_fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "nested_item".to_string(),
            input: "nested_list".to_string(),
            at_once: None,
            body: vec![StepAst {
                id: "nested_s".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Set {
                    output: "a_val".to_string(),
                    value: "1".to_string(),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            }],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };

    let inner_b = StepAst {
        id: "inner_fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "nested_item".to_string(),
            input: "nested_list".to_string(),
            at_once: None,
            body: vec![StepAst {
                id: "nested_s".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Set {
                    output: "b_val".to_string(),
                    value: "999".to_string(),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            }],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };

    let outer_step_a = StepAst {
        id: "outer_fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "item".to_string(),
            input: "items".to_string(),
            at_once: None,
            body: vec![inner_a],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let outer_step_b = StepAst {
        id: "outer_fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "item".to_string(),
            input: "items".to_string(),
            at_once: None,
            body: vec![inner_b],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };

    let source_a = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![outer_step_a],
        result: None,
        examples: vec![],
    });
    let source_b = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![outer_step_b],
        result: None,
        examples: vec![],
    });

    let digest_a = canonical_digest_part05(&source_a);
    let digest_b = canonical_digest_part05(&source_b);

    assert_ne!(
        digest_a, digest_b,
        "Nested ForEach content change must change outer ForEach workflow digest"
    );
}

#[test]
fn foreach_nested_foreach_vs_flat_set_body_produces_different_workflow_digest() {
    let nested_step = StepAst {
        id: "fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "item".to_string(),
            input: "items".to_string(),
            at_once: None,
            body: vec![StepAst {
                id: "inner_fe".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::ForEach {
                    variable: "nested_item".to_string(),
                    input: "nested_list".to_string(),
                    at_once: None,
                    body: vec![set_body_step("ns1", "x", "1")],
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            }],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let flat_step = StepAst {
        id: "fe".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "item".to_string(),
            input: "items".to_string(),
            at_once: None,
            body: vec![set_body_step("inner_s", "x", "1")],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };

    let source_nested = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![nested_step],
        result: None,
        examples: vec![],
    });
    let source_flat = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![flat_step],
        result: None,
        examples: vec![],
    });

    let digest_nested = canonical_digest_part05(&source_nested);
    let digest_flat = canonical_digest_part05(&source_flat);

    assert_ne!(
        digest_nested, digest_flat,
        "Nested ForEach body must produce different digest than flat Set body"
    );
}

#[test]
fn foreach_body_set_vs_finish_produces_different_workflow_digest() {
    let body_set = vec![set_body_step("s1", "x", "1")];
    let body_finish = vec![finish_body_step("s1", 42)];

    let source_set = foreach_workflow("item".to_string(), "items".to_string(), None, body_set);
    let source_finish =
        foreach_workflow("item".to_string(), "items".to_string(), None, body_finish);

    let digest_set = canonical_digest_part05(&source_set);
    let digest_finish = canonical_digest_part05(&source_finish);

    assert_ne!(
        digest_set, digest_finish,
        "ForEach with Set body must produce different workflow digest than Finish body"
    );
}

#[test]
fn foreach_body_finish_string_result_differs_from_integer_result()
-> Result<(), Box<dyn std::error::Error>> {
    let body_str = vec![StepAst {
        id: "s1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::String("42".to_string()),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let body_int = vec![finish_body_step("s1", 42)];

    let foreach_str = foreach_step("item", "items", None, body_str);
    let foreach_int = foreach_step("item", "items", None, body_int);

    let digest_str = step_digest_bytes(&foreach_str)?;
    let digest_int = step_digest_bytes(&foreach_int)?;

    check_assert_ne!(
        digest_str,
        digest_int,
        "ForEach body Finish with String result must differ from Integer result"
    );
    Ok(())
}
