use super::*;

#[test]
fn slot_from_text_valid_integer() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("42", 0, "test.field");
    check_assert_eq!(result?, vb_core::ids::SlotIdx::new(42),);
    Ok(())
}

#[test]
fn slot_from_text_valid_zero_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("0", 0, "test.field");
    check_assert_eq!(result?, vb_core::ids::SlotIdx::new(0),);
    Ok(())
}

#[test]
fn slot_from_text_valid_u16_max_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("65535", 0, "test.field");
    check_assert_eq!(result?, vb_core::ids::SlotIdx::new(65535),);
    Ok(())
}

#[test]
fn slot_from_text_out_of_range() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("65536", 0, "test.field");
    match result {
        Err(crate::CompileErrors(errors)) => {
            check_condition!(
                errors.iter().any(|e| matches!(
                    e,
                    crate::CompileError::SlotIndexOutOfRange { value }
                    if *value == 65536i64
                )),
                "slot_from_text must reject value exceeding u16::MAX, got: {:?}",
                errors
            );
        }
        other => {
            return Err(format!("expected SlotIndexOutOfRange error, got: {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn slot_from_text_non_integer() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("abc", 1, "test");
    match result {
        Err(crate::CompileErrors(errors)) => {
            check_condition!(
                errors.iter().any(|e| matches!(
                    e,
                    crate::CompileError::StepFieldShape { expected, .. }
                    if *expected == "integer string"
                )),
                "slot_from_text must reject non-integer text, got: {:?}",
                errors
            );
        }
        other => return Err(format!("expected StepFieldShape error, got: {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn slot_from_text_empty_string() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("", 3, "choose.branches[].when");
    match result {
        Err(crate::CompileErrors(errors)) => {
            check_condition!(
                errors.iter().any(|e| matches!(
                    e,
                    crate::CompileError::StepFieldShape { step, field, expected }
                    if *step == 3
                    && *field == "choose.branches[].when"
                    && expected.contains("non-empty")
                )),
                "slot_from_text must reject empty string, got: {:?}",
                errors
            );
        }
        other => return Err(format!("expected StepFieldShape error, got: {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn slot_from_text_negative() -> Result<(), Box<dyn std::error::Error>> {
    let result = slot_from_text("-1", 0, "test");
    match result {
        Err(crate::CompileErrors(errors)) => {
            check_condition!(
                errors.iter().any(|e| matches!(
                    e,
                    crate::CompileError::SlotIndexOutOfRange { value }
                    if *value == -1i64
                )),
                "slot_from_text must reject negative integer, got: {:?}",
                errors
            );
        }
        other => {
            return Err(format!("expected SlotIndexOutOfRange error, got: {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn lower_choose_fanout_exceeds_limit() {
    let branches: Vec<vb_core::SlotBranch> = (0..65u16)
        .map(|i| vb_core::SlotBranch {
            condition: vb_core::ids::SlotIdx::new(i),
            target: vb_core::ids::StepIdx::new(100),
        })
        .collect();
    let mut builder = crate::SlotCompiler::new();
    let result = lower_choose(vb_core::ids::StepIdx::new(0), branches, None, &mut builder);
    assert!(
        matches!(
            result,
            Err(crate::CompileError::PrimitiveLoweringLimitExceeded {
                primitive: "choose",
                field: "branches",
                value: 65,
                limit: 64,
            })
        ),
        "lower_choose must reject 65 branches at defense-in-depth, got: {:?}",
        result
    );
}
