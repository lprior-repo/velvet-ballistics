use crate::{CompileError, CompileErrors};

pub(super) fn emitted_at_once(
    index: usize,
    raw: Option<u32>,
    max_fanout: u16,
    body: &[crate::StepAst],
) -> Result<Option<u16>, CompileErrors> {
    let Some(requested) = raw else {
        return Ok(None);
    };
    if requested > u32::from(max_fanout) {
        return Err(CompileErrors(vec![CompileError::StepFieldShape {
            step: index,
            field: "for_each.at_once",
            expected: "a concurrency bound no larger than the fanout limit",
        }]));
    }
    if !super::super::iteration_body::uses_concurrent_lowering(raw, body) {
        return Ok(None);
    }
    u16::try_from(requested).map(Some).map_err(|_| {
        CompileErrors(vec![CompileError::StepFieldShape {
            step: index,
            field: "for_each.at_once",
            expected: "a positive concurrency upper bound",
        }])
    })
}
