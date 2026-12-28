use crate::mod_compile_lowering::part_05::{digest_author_value, digest_step_primitive};
use crate::{AuthorEntry, AuthorValue, CompileError, StepAst, StepPrimitive};
use blake3::Hasher;

const TAG_STRING: u8 = 0x01;
const TAG_I64: u8 = 0x02;
const TAG_U16: u8 = 0x03;
const TAG_U32: u8 = 0x04;
const TAG_SOME: u8 = 0x10;
const TAG_NONE: u8 = 0x11;
const TAG_END: u8 = 0x22;

fn base_string(hasher: &mut Hasher, value: &str) -> Result<(), Box<dyn std::error::Error>> {
    hasher.update(&[TAG_STRING]);
    let len = u32::try_from(value.len())?;
    hasher.update(&len.to_le_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}

fn base_len(hasher: &mut Hasher, value: usize) -> Result<(), Box<dyn std::error::Error>> {
    let len = u32::try_from(value)?;
    hasher.update(&len.to_le_bytes());
    Ok(())
}

fn base_i64(hasher: &mut Hasher, value: i64) {
    hasher.update(&[TAG_I64]);
    hasher.update(&value.to_le_bytes());
}

fn base_u16(hasher: &mut Hasher, value: u16) {
    hasher.update(&[TAG_U16]);
    hasher.update(&value.to_le_bytes());
}

fn base_u32(hasher: &mut Hasher, value: u32) {
    hasher.update(&[TAG_U32]);
    hasher.update(&value.to_le_bytes());
}

fn base_optional_string(
    hasher: &mut Hasher,
    tag: &[u8],
    value: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    hasher.update(tag);
    match value {
        Some(s) => {
            hasher.update(&[TAG_SOME]);
            base_string(hasher, s)?;
        }
        None => {
            hasher.update(&[TAG_NONE]);
        }
    }
    Ok(())
}

fn base_optional_u32(hasher: &mut Hasher, tag: &[u8], value: Option<u32>) {
    hasher.update(tag);
    base_u32(hasher, value.unwrap_or(1));
}

fn base_scalar(
    hasher: &mut Hasher,
    value: &crate::ScalarValue,
) -> Result<(), Box<dyn std::error::Error>> {
    match value {
        crate::ScalarValue::String(s) => {
            hasher.update(&[0x01]);
            base_string(hasher, s)?;
        }
        crate::ScalarValue::Integer(n) => {
            hasher.update(&[0x02]);
            base_i64(hasher, *n);
        }
        _ => return Err("test baseline never sees unknown scalar variant".into()),
    }
    Ok(())
}

fn base_author_value(
    hasher: &mut Hasher,
    value: &AuthorValue,
) -> Result<(), Box<dyn std::error::Error>> {
    match value {
        AuthorValue::Null => {
            hasher.update(&[0x00]);
        }
        AuthorValue::Bool(b) => {
            hasher.update(&[0x01]);
            hasher.update(&[if *b { 1 } else { 0 }]);
        }
        AuthorValue::I64(n) => {
            hasher.update(&[0x02]);
            base_i64(hasher, *n);
        }
        AuthorValue::Text(s) => {
            hasher.update(&[0x03]);
            base_string(hasher, s)?;
        }
        AuthorValue::Sequence(seq) => {
            hasher.update(&[0x04]);
            base_len(hasher, seq.len())?;
            for item in seq {
                base_author_value(hasher, item)?;
            }
            hasher.update(&[TAG_END]);
        }
        AuthorValue::Mapping(entries) => {
            hasher.update(&[0x05]);
            let mut sorted: Vec<&AuthorEntry<AuthorValue>> = entries.iter().collect();
            sorted.sort_by(|a, b| a.key.cmp(&b.key));
            base_len(hasher, sorted.len())?;
            for entry in sorted {
                base_string(hasher, &entry.key)?;
                base_author_value(hasher, &entry.value)?;
            }
            hasher.update(&[TAG_END]);
        }
        _ => return Err("test baseline never sees unknown author variant".into()),
    }
    Ok(())
}

fn base_step(hasher: &mut Hasher, step: &StepAst) -> Result<(), Box<dyn std::error::Error>> {
    base_string(hasher, &step.id)?;
    base_optional_string(hasher, b"step_name:", step.name.as_deref())?;
    base_optional_string(hasher, b"step_condition:", step.condition.as_deref())?;
    hasher.update(b"step_primitive:");
    base_primitive(hasher, &step.primitive)?;
    hasher.update(b"step_with:");
    match &step.with {
        Some(value) => {
            hasher.update(&[1]);
            base_author_value(hasher, value)?;
        }
        None => {
            hasher.update(&[0]);
        }
    }
    hasher.update(b"step_retry:");
    if let Some(retry) = &step.retry {
        hasher.update(&[TAG_SOME]);
        base_u16(hasher, retry.max_attempts);
        base_optional_string(hasher, b"retry_delay:", retry.delay.as_deref())?;
    } else {
        hasher.update(&[TAG_NONE]);
    }
    hasher.update(b"step_on_error:");
    if let Some(handler) = &step.on_error {
        hasher.update(&[TAG_SOME]);
        base_string(hasher, &handler.handler)?;
    } else {
        hasher.update(&[TAG_NONE]);
    }
    base_optional_string(hasher, b"step_then:", step.then.as_deref())?;
    Ok(())
}

fn base_body(hasher: &mut Hasher, body: &[StepAst]) -> Result<(), Box<dyn std::error::Error>> {
    base_len(hasher, body.len())?;
    for step in body {
        base_step(hasher, step)?;
    }
    hasher.update(&[TAG_END]);
    Ok(())
}

#[allow(clippy::too_many_lines)]
fn base_primitive(
    hasher: &mut Hasher,
    primitive: &StepPrimitive,
) -> Result<(), Box<dyn std::error::Error>> {
    match primitive {
        StepPrimitive::Set { output, value } => {
            hasher.update(b"set");
            base_string(hasher, output)?;
            base_string(hasher, value)?;
        }
        StepPrimitive::Save { value } => {
            hasher.update(b"save");
            base_scalar(hasher, value)?;
        }
        StepPrimitive::Do { action, input } => {
            hasher.update(b"do");
            base_string(hasher, action)?;
            base_string(hasher, input)?;
        }
        StepPrimitive::Choose {
            branches,
            otherwise,
        } => {
            hasher.update(b"choose");
            base_len(hasher, branches.len())?;
            for branch in branches {
                base_string(hasher, &branch.when)?;
                base_len(hasher, branch.steps.len())?;
                for step in &branch.steps {
                    base_step(hasher, step)?;
                }
                hasher.update(&[TAG_END]);
            }
            hasher.update(&[TAG_END]);
            base_optional_string(hasher, b"otherwise:", otherwise.as_deref())?;
        }
        StepPrimitive::ForEach {
            variable,
            input,
            at_once,
            body,
        } => {
            hasher.update(b"for_each");
            base_string(hasher, variable)?;
            base_string(hasher, input)?;
            base_optional_u32(hasher, b"at_once:", *at_once);
            base_body(hasher, body)?;
        }
        StepPrimitive::Together { branches } => {
            hasher.update(b"together");
            let count = u16::try_from(branches.len())?;
            base_u16(hasher, count);
            for branch in branches {
                base_string(hasher, &branch.label)?;
                base_len(hasher, branch.steps.len())?;
                for step in &branch.steps {
                    base_step(hasher, step)?;
                }
                hasher.update(&[TAG_END]);
            }
            hasher.update(&[TAG_END]);
        }
        StepPrimitive::Collect {
            variable,
            source,
            pages,
            items,
            body,
        } => {
            hasher.update(b"collect");
            base_string(hasher, variable)?;
            base_string(hasher, source)?;
            base_optional_u32(hasher, b"pages:", *pages);
            base_optional_u32(hasher, b"items:", *items);
            base_body(hasher, body)?;
        }
        StepPrimitive::Aggregate {
            variable,
            input,
            each: _,
            initial,
            body,
        } => {
            hasher.update(b"aggregate");
            base_string(hasher, variable)?;
            base_string(hasher, input)?;
            base_string(hasher, initial)?;
            base_body(hasher, body)?;
        }
        StepPrimitive::Wait { event, timeout } => {
            hasher.update(b"wait");
            base_optional_string(hasher, b"event:", event.as_deref())?;
            base_optional_string(hasher, b"timeout:", timeout.as_deref())?;
        }
        StepPrimitive::Ask { prompt, timeout } => {
            hasher.update(b"ask");
            base_string(hasher, prompt)?;
            base_optional_string(hasher, b"timeout:", timeout.as_deref())?;
        }
        StepPrimitive::Finish { result } => {
            hasher.update(b"finish");
            base_scalar(hasher, result)?;
        }
        StepPrimitive::Repeat { max_attempts, body } => {
            hasher.update(b"repeat");
            base_u16(hasher, *max_attempts);
            base_body(hasher, body)?;
        }
        _ => return Err("test baseline never sees unknown primitive variant".into()),
    }
    Ok(())
}

fn base_primitive_bytes(primitive: &StepPrimitive) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let mut hasher = Hasher::new();
    base_primitive(&mut hasher, primitive)?;
    Ok(*hasher.finalize().as_bytes())
}

fn prod_primitive_bytes(primitive: &StepPrimitive) -> Result<[u8; 32], Box<dyn std::error::Error>> {
    let mut hasher = Hasher::new();
    digest_step_primitive(&mut hasher, primitive)?;
    Ok(*hasher.finalize().as_bytes())
}

fn set_leaf(id: &str) -> StepAst {
    StepAst {
        id: id.to_string(),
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
    }
}

fn foreach_wrap(id: &str, body: Vec<StepAst>) -> StepAst {
    StepAst {
        id: id.to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "v".to_string(),
            input: "items".to_string(),
            at_once: None,
            body,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}

fn build_foreach_chain(levels: usize) -> StepPrimitive {
    let mut body = vec![set_leaf("leaf")];
    let mut remaining = levels;
    while remaining > 1 {
        body = vec![foreach_wrap("nest", body)];
        remaining = remaining.saturating_sub(1);
    }
    StepPrimitive::ForEach {
        variable: "v".to_string(),
        input: "items".to_string(),
        at_once: None,
        body,
    }
}

fn build_seq_chain(depth: usize) -> AuthorValue {
    let mut value = AuthorValue::Text("leaf".to_string());
    for _ in 0..depth {
        value = AuthorValue::Sequence(vec![value]);
    }
    value
}

fn build_map_chain(depth: usize) -> AuthorValue {
    let mut value = AuthorValue::Text("leaf".to_string());
    for _ in 0..depth {
        value = AuthorValue::Mapping(vec![AuthorEntry {
            key: "k".to_string(),
            value,
        }]);
    }
    value
}

fn run_primitive_bounded(
    primitive: StepPrimitive,
) -> Result<Result<(), crate::CompileErrors>, Box<dyn std::error::Error>> {
    Ok(std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut hasher = Hasher::new();
            digest_step_primitive(&mut hasher, &primitive)
        })?
        .join()
        .map_err(|_| "join bounded digest thread failed")?)
}

fn run_author_bounded(
    value: AuthorValue,
) -> Result<Result<(), crate::CompileErrors>, Box<dyn std::error::Error>> {
    Ok(std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut hasher = Hasher::new();
            digest_author_value(&mut hasher, &value)
        })?
        .join()
        .map_err(|_| "join bounded author digest thread failed")?)
}

#[test]
fn digest_foreach_chain_64_matches_recursive_baseline() -> Result<(), Box<dyn std::error::Error>> {
    let primitive = build_foreach_chain(64);
    check_assert_eq!(
        prod_primitive_bytes(&primitive)?,
        base_primitive_bytes(&primitive)?,
        "64-deep iterative digest must equal recursive baseline byte-for-byte"
    );
    Ok(())
}

#[test]
fn digest_foreach_chain_64_in_bounded_thread_no_overflow() -> Result<(), Box<dyn std::error::Error>>
{
    let primitive = build_foreach_chain(64);
    let expected = base_primitive_bytes(&primitive)?;
    let result = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let mut hasher = Hasher::new();
            digest_step_primitive(&mut hasher, &primitive)?;
            Ok::<_, crate::CompileErrors>(*hasher.finalize().as_bytes())
        })?
        .join()
        .map_err(|_| "join bounded thread failed")??;
    check_assert_eq!(
        result,
        expected,
        "64-deep digest on 256KiB stack must equal baseline without stack overflow"
    );
    Ok(())
}

#[test]
fn digest_foreach_chain_65_fails_closed_without_stack_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    let primitive = build_foreach_chain(65);
    let result = run_primitive_bounded(primitive)?;
    match result {
        Err(errors) => check_condition!(
            errors
                .0
                .iter()
                .any(|e| matches!(e, CompileError::PrimitiveLoweringLimitExceeded { .. })),
            "65-deep must fail with PrimitiveLoweringLimitExceeded, got {errors:?}"
        ),
        Ok(()) => return Err("65-deep must fail closed, not succeed".into()),
    }
    Ok(())
}

#[test]
fn digest_author_seq_chain_64_matches_recursive_baseline() -> Result<(), Box<dyn std::error::Error>>
{
    let value = build_seq_chain(64);
    let mut prod_hasher = Hasher::new();
    digest_author_value(&mut prod_hasher, &value)?;
    let prod = *prod_hasher.finalize().as_bytes();
    let mut base_hasher = Hasher::new();
    base_author_value(&mut base_hasher, &value)?;
    check_assert_eq!(
        prod,
        *base_hasher.finalize().as_bytes(),
        "64-deep AuthorValue sequence digest must equal recursive baseline"
    );
    Ok(())
}

#[test]
fn digest_author_seq_chain_65_fails_closed_without_stack_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    let value = build_seq_chain(65);
    let result = run_author_bounded(value)?;
    match result {
        Err(errors) => check_condition!(
            errors
                .0
                .iter()
                .any(|e| matches!(e, CompileError::PrimitiveLoweringLimitExceeded { .. })),
            "65-deep AuthorValue must fail with PrimitiveLoweringLimitExceeded, got {errors:?}"
        ),
        Ok(()) => return Err("65-deep AuthorValue must fail closed, not succeed".into()),
    }
    Ok(())
}

#[test]
fn digest_author_map_chain_64_matches_recursive_baseline() -> Result<(), Box<dyn std::error::Error>>
{
    let value = build_map_chain(64);
    let mut prod_hasher = Hasher::new();
    digest_author_value(&mut prod_hasher, &value)?;
    let prod = *prod_hasher.finalize().as_bytes();
    let mut base_hasher = Hasher::new();
    base_author_value(&mut base_hasher, &value)?;
    check_assert_eq!(
        prod,
        *base_hasher.finalize().as_bytes(),
        "64-deep AuthorValue mapping digest must equal recursive baseline"
    );
    Ok(())
}

#[test]
fn digest_author_map_chain_65_fails_closed_without_stack_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    let value = build_map_chain(65);
    let result = run_author_bounded(value)?;
    match result {
        Err(errors) => check_condition!(
            errors
                .0
                .iter()
                .any(|e| matches!(e, CompileError::PrimitiveLoweringLimitExceeded { .. })),
            "65-deep AuthorValue mapping must fail with PrimitiveLoweringLimitExceeded"
        ),
        Ok(()) => return Err("65-deep AuthorValue mapping must fail closed, not succeed".into()),
    }
    Ok(())
}

#[test]
fn digest_mixed_nested_primitives_match_recursive_baseline()
-> Result<(), Box<dyn std::error::Error>> {
    let leaf = set_leaf("leaf");
    let repeat_step = StepAst {
        id: "r".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Repeat {
            max_attempts: 3,
            body: vec![leaf.clone()],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let together_step = StepAst {
        id: "t".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Together {
            branches: vec![crate::TogetherBranch {
                label: "b1".to_string(),
                steps: vec![repeat_step],
            }],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let choose_step = StepAst {
        id: "c".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Choose {
            branches: vec![crate::ChooseBranch {
                when: "yes".to_string(),
                steps: vec![together_step],
            }],
            otherwise: Some("done".to_string()),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let collect_step = StepAst {
        id: "co".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Collect {
            variable: "v".to_string(),
            source: "s".to_string(),
            pages: None,
            items: None,
            body: vec![choose_step],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let primitive = StepPrimitive::ForEach {
        variable: "v".to_string(),
        input: "items".to_string(),
        at_once: Some(2),
        body: vec![collect_step],
    };
    check_assert_eq!(
        prod_primitive_bytes(&primitive)?,
        base_primitive_bytes(&primitive)?,
        "mixed ForEach/Collect/Choose/Together/Repeat nesting must match baseline"
    );
    Ok(())
}

fn build_workflow_source_with_chain(levels: usize) -> crate::WorkflowSource {
    let mut body = vec![set_leaf("leaf")];
    let mut remaining = levels;
    while remaining > 1 {
        body = vec![foreach_wrap("nest", body)];
        remaining = remaining.saturating_sub(1);
    }
    let top = StepAst {
        id: "top".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "v".to_string(),
            input: "items".to_string(),
            at_once: None,
            body,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    crate::WorkflowSource::new(crate::WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "tco".to_string(),
        trigger: crate::TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![top],
        result: None,
        examples: vec![],
    })
}

#[test]
fn canonical_digest_64_deep_succeeds_and_is_deterministic() -> Result<(), Box<dyn std::error::Error>>
{
    use crate::mod_compile_lowering::part_05::canonical_digest;
    let source = build_workflow_source_with_chain(64);
    let first = canonical_digest(&source)?;
    let second = canonical_digest(&source)?;
    check_assert_eq!(
        first,
        second,
        "canonical_digest must be deterministic through iterative path"
    );
    check_condition!(
        !first.as_bytes().iter().all(|&b| b == 0),
        "canonical_digest must be non-zero"
    );
    Ok(())
}

#[test]
fn canonical_digest_64_deep_in_bounded_thread_no_overflow() -> Result<(), Box<dyn std::error::Error>>
{
    use crate::mod_compile_lowering::part_05::canonical_digest;
    let source = build_workflow_source_with_chain(64);
    let expected = canonical_digest(&source)?;
    let result = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || canonical_digest(&source))?
        .join()
        .map_err(|_| "join bounded thread failed")??;
    check_assert_eq!(
        result,
        expected,
        "canonical_digest on bounded stack must equal baseline"
    );
    Ok(())
}

#[test]
fn canonical_digest_65_deep_fails_closed_without_stack_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::mod_compile_lowering::part_05::canonical_digest;
    let source = build_workflow_source_with_chain(65);
    let result = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || canonical_digest(&source))?
        .join()
        .map_err(|_| "join bounded thread failed")?;
    match result {
        Err(errors) => check_condition!(
            errors
                .0
                .iter()
                .any(|e| matches!(e, CompileError::PrimitiveLoweringLimitExceeded { .. })),
            "65-deep canonical_digest must fail with PrimitiveLoweringLimitExceeded, got {errors:?}"
        ),
        Ok(_) => return Err("65-deep canonical_digest must fail closed, not succeed".into()),
    }
    Ok(())
}

#[test]
fn validate_branch_counts_65_deep_fails_closed() -> Result<(), Box<dyn std::error::Error>> {
    use crate::mod_compile_lowering::part_05::validate_branch_counts;
    use crate::{TriggerAst, WorkflowSource, WorkflowSourceParts};
    let mut body = vec![set_leaf("leaf")];
    let mut remaining = 65_usize;
    while remaining > 1 {
        body = vec![foreach_wrap("nest", body)];
        remaining = remaining.saturating_sub(1);
    }
    let top = StepAst {
        id: "top".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable: "v".to_string(),
            input: "items".to_string(),
            at_once: None,
            body,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let source = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "tco".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![top],
        result: None,
        examples: vec![],
    });
    let result = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || validate_branch_counts(&source))?
        .join()
        .map_err(|_| "join bounded validate thread failed")?;
    match result {
        Err(errors) => check_condition!(
            errors
                .0
                .iter()
                .any(|e| matches!(e, CompileError::PrimitiveLoweringLimitExceeded { .. })),
            "validate must fail closed at 65-deep, got {errors:?}"
        ),
        Ok(()) => return Err("validate must fail closed at 65-deep, not succeed".into()),
    }
    Ok(())
}

#[test]
fn digest_nested_with_payload_matches_recursive_baseline() -> Result<(), Box<dyn std::error::Error>>
{
    let mut step = set_leaf("payload");
    step.with = Some(AuthorValue::Mapping(vec![AuthorEntry {
        key: "args".into(),
        value: AuthorValue::Sequence(vec![
            AuthorValue::Bool(true),
            AuthorValue::I64(7),
            AuthorValue::Text("$vars.seed".into()),
        ]),
    }]));
    let primitive = StepPrimitive::Repeat {
        max_attempts: 2,
        body: vec![step],
    };
    check_assert_eq!(
        prod_primitive_bytes(&primitive)?,
        base_primitive_bytes(&primitive)?
    );
    Ok(())
}
