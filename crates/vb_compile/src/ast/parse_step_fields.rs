#![forbid(unsafe_code)]
use super::parse_values::parse_value_with_depth;
use super::types::{AstMapEntry, AstValue};
use crate::CompileError;
use saphyr::Yaml;
use vb_core::{SlotIdx, StepIdx};

pub(super) fn parse_value_fields(
    body: &Yaml<'_>,
    step: usize,
) -> Result<Vec<AstMapEntry<AstValue>>, CompileError> {
    let mapping = body.as_mapping().ok_or(CompileError::StepFieldShape {
        step,
        field: "save",
        expected: "an object",
    })?;
    let mut fields = Vec::with_capacity(mapping.len());
    for (key, value) in mapping {
        fields.push(value_field_with_depth(key, value, 0)?);
    }
    Ok(fields)
}

pub(super) fn value_field_with_depth(
    key: &Yaml<'_>,
    value: &Yaml<'_>,
    depth: u16,
) -> Result<AstMapEntry<AstValue>, CompileError> {
    let name = key.as_str().ok_or_else(crate::non_string_key_error)?;
    Ok(AstMapEntry {
        name: name.into(),
        value: parse_value_with_depth(value, depth)?,
        mark: None,
    })
}

pub(super) fn step_str<'a>(
    step: &'a Yaml<'a>,
    index: usize,
    field: &'static str,
) -> Result<&'a str, CompileError> {
    step.as_mapping_get(field)
        .ok_or(CompileError::MissingStepField { step: index, field })?
        .as_str()
        .ok_or(CompileError::StepFieldShape {
            step: index,
            field,
            expected: "a string",
        })
}

pub(super) fn step_field<'a>(
    body: &'a Yaml<'a>,
    step: usize,
    field: &'static str,
) -> Result<&'a Yaml<'a>, CompileError> {
    body.as_mapping_get(field)
        .ok_or(CompileError::MissingStepField { step, field })
}

pub(super) fn parse_step_idx(node: &Yaml<'_>, step: usize) -> Result<StepIdx, CompileError> {
    let value = node.as_integer().ok_or(CompileError::StepFieldShape {
        step,
        field: "branch target",
        expected: "an integer step index",
    })?;
    let raw = u16::try_from(value).map_err(|_| CompileError::BranchTargetOutOfRange { value })?;
    Ok(StepIdx::new(raw))
}

pub(super) fn parse_slot_idx(
    node: &Yaml<'_>,
    step: usize,
    field: &'static str,
) -> Result<SlotIdx, CompileError> {
    let value = node.as_integer().ok_or(CompileError::StepFieldShape {
        step,
        field,
        expected: "an integer slot index",
    })?;
    let raw = u16::try_from(value).map_err(|_| CompileError::SlotIndexOutOfRange { value })?;
    Ok(SlotIdx::new(raw))
}

pub(super) fn parse_step_idx_sequence(
    node: &Yaml<'_>,
    step: usize,
    field: &'static str,
) -> Result<Vec<StepIdx>, CompileError> {
    let sequence = node.as_sequence().ok_or(CompileError::StepFieldShape {
        step,
        field,
        expected: "a sequence of integer step indexes",
    })?;
    let mut targets = Vec::with_capacity(sequence.len());
    for item in sequence {
        targets.push(parse_step_idx(item, step)?);
    }
    Ok(targets)
}

pub(super) fn parse_u32_field(
    body: &Yaml<'_>,
    step: usize,
    field: &'static str,
) -> Result<u32, CompileError> {
    let value = step_field(body, step, field)?.as_integer().ok_or({
        CompileError::StepFieldShape {
            step,
            field,
            expected: "a non-negative u32 integer",
        }
    })?;
    u32::try_from(value).map_err(|_| CompileError::PrimitiveLoweringLimitExceeded {
        primitive: field,
        field,
        value: integer_error_value(value),
        limit: usize::try_from(u32::MAX).map_or(usize::MAX, |limit| limit),
    })
}

pub(super) fn parse_u16_field(
    body: &Yaml<'_>,
    step: usize,
    field: &'static str,
) -> Result<u16, CompileError> {
    let value = step_field(body, step, field)?.as_integer().ok_or({
        CompileError::StepFieldShape {
            step,
            field,
            expected: "a non-negative u16 integer",
        }
    })?;
    u16::try_from(value).map_err(|_| CompileError::PrimitiveLoweringLimitExceeded {
        primitive: field,
        field,
        value: integer_error_value(value),
        limit: usize::from(u16::MAX),
    })
}

fn integer_error_value(value: i64) -> usize {
    match usize::try_from(value) {
        Ok(value) => value,
        Err(_) => usize::MAX,
    }
}

pub(super) fn parse_action_idx(
    node: &Yaml<'_>,
    step: usize,
) -> Result<vb_core::ActionId, CompileError> {
    let value = node.as_integer().ok_or(CompileError::StepFieldShape {
        step,
        field: "action",
        expected: "an integer action id",
    })?;
    let raw = u16::try_from(value).map_err(|_| CompileError::PrimitiveLoweringLimitExceeded {
        primitive: "run",
        field: "action",
        value: integer_error_value(value),
        limit: usize::from(u16::MAX),
    })?;
    Ok(vb_core::ActionId::new(raw))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CompileError;
    use saphyr::LoadableYamlNode;

    fn parse_yaml(s: &str) -> Result<Yaml<'static>, String> {
        Yaml::load_from_str(s)
            .map_err(|err| format!("yaml parse failed: {err}"))?
            .into_iter()
            .next()
            .ok_or_else(|| "expected single yaml document".to_owned())
    }

    #[test]
    fn parse_u16_field_accepts_boundary_values() -> Result<(), String> {
        let zero_node = parse_yaml("max_attempts: 0")?;
        check_assert_eq!(parse_u16_field(&zero_node, 0, "max_attempts"), Ok(0));

        let max_node = parse_yaml("max_attempts: 65535")?;
        check_assert_eq!(parse_u16_field(&max_node, 0, "max_attempts"), Ok(u16::MAX));
        Ok(())
    }

    #[test]
    fn parse_u16_field_rejects_over_max() -> Result<(), String> {
        let over_node = parse_yaml("max_attempts: 65536")?;
        check_condition!(matches!(
            parse_u16_field(&over_node, 0, "max_attempts"),
            Err(CompileError::PrimitiveLoweringLimitExceeded { .. })
        ));
        Ok(())
    }

    #[test]
    fn parse_u16_field_rejects_negative_integer() -> Result<(), String> {
        let neg_node = parse_yaml("max_attempts: -1")?;
        check_condition!(matches!(
            parse_u16_field(&neg_node, 0, "max_attempts"),
            Err(CompileError::PrimitiveLoweringLimitExceeded { .. })
        ));
        Ok(())
    }

    #[test]
    fn parse_u16_field_rejects_non_integer() -> Result<(), String> {
        let str_node = parse_yaml("max_attempts: hello")?;
        check_condition!(matches!(
            parse_u16_field(&str_node, 0, "max_attempts"),
            Err(CompileError::StepFieldShape { .. })
        ));
        Ok(())
    }

    #[test]
    fn parse_step_idx_reports_owning_step_index() -> Result<(), String> {
        let str_node = parse_yaml("not_an_index")?;
        check_condition!(matches!(
            parse_step_idx(&str_node, 3),
            Err(CompileError::StepFieldShape {
                step: 3,
                field: "branch target",
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn parse_value_fields_reports_owning_step_index() -> Result<(), String> {
        let scalar_node = parse_yaml("123")?;
        check_condition!(matches!(
            parse_value_fields(&scalar_node, 4),
            Err(CompileError::StepFieldShape {
                step: 4,
                field: "save",
                ..
            })
        ));
        Ok(())
    }

    #[test]
    fn integer_error_value_returns_value_when_in_range() {
        assert_eq!(integer_error_value(42), 42);
        assert_eq!(integer_error_value(0), 0);
        let expected = usize::try_from(i64::MAX).map_or(usize::MAX, |value| value);
        assert_eq!(integer_error_value(i64::MAX), expected);
    }

    #[test]
    fn integer_error_value_returns_max_for_out_of_range() {
        assert_eq!(integer_error_value(-1), usize::MAX);
        assert_eq!(integer_error_value(i64::MIN), usize::MAX);
    }
}
