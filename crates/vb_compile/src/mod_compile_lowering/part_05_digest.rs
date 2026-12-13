#![allow(unused_imports)]

#[path = "part_05_digest_primitive.rs"]
mod part_05_digest_primitive;

#[path = "part_05_digest_step.rs"]
mod part_05_digest_step;

pub(crate) use part_05_digest_primitive::digest_step_primitive;

#[path = "part_05_digest_validate.rs"]
mod part_05_digest_validate;

pub(crate) use part_05_digest_validate::{digest_author_value, validate_branch_counts};

#[path = "part_05_digest_sections.rs"]
mod part_05_digest_sections;

use part_05_digest_sections::{
    digest_inputs, digest_result_mapping, digest_secrets, digest_trigger, digest_vars,
};

use crate::mod_compile_errors::{CompileError, CompileErrors};
use vb_core::WorkflowDigest;

#[path = "digest_scalar.rs"]
mod digest_scalar;
use digest_scalar::digest_scalar_value;

const TAG_STRING: u8 = 0x01;
const TAG_I64: u8 = 0x02;
const TAG_U16: u8 = 0x03;
const TAG_U32: u8 = 0x04;
const TAG_SOME: u8 = 0x10;
const TAG_NONE: u8 = 0x11;
const TAG_END: u8 = 0x22;

const DOMAIN_SOURCE: &[u8] = b"vb-source-v3:";

fn digest_error(message: &str) -> CompileErrors {
    CompileErrors(vec![CompileError::CanonicalYaml {
        category: "digest",
        message: message.into(),
    }])
}

fn digest_string(hasher: &mut blake3::Hasher, value: &str) -> Result<(), CompileErrors> {
    hasher.update(&[TAG_STRING]);
    let len =
        u32::try_from(value.len()).map_err(|_| digest_error("string length exceeds u32 range"))?;
    hasher.update(&len.to_le_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}

fn digest_len(hasher: &mut blake3::Hasher, value: usize) -> Result<(), CompileErrors> {
    let len =
        u32::try_from(value).map_err(|_| digest_error("container length exceeds u32 range"))?;
    hasher.update(&len.to_le_bytes());
    Ok(())
}

fn digest_i64(hasher: &mut blake3::Hasher, value: i64) {
    hasher.update(&[TAG_I64]);
    hasher.update(&value.to_le_bytes());
}

fn digest_u16(hasher: &mut blake3::Hasher, value: u16) {
    hasher.update(&[TAG_U16]);
    hasher.update(&value.to_le_bytes());
}

fn digest_u32(hasher: &mut blake3::Hasher, value: u32) {
    hasher.update(&[TAG_U32]);
    hasher.update(&value.to_le_bytes());
}

fn digest_optional_string(
    hasher: &mut blake3::Hasher,
    field_tag: &[u8],
    value: Option<&str>,
) -> Result<(), CompileErrors> {
    hasher.update(field_tag);
    match value {
        Some(s) => {
            hasher.update(&[TAG_SOME]);
            digest_string(hasher, s)?;
        }
        None => {
            hasher.update(&[TAG_NONE]);
        }
    }
    Ok(())
}

fn digest_optional_u32(
    hasher: &mut blake3::Hasher,
    field_tag: &[u8],
    value: Option<u32>,
) -> Result<(), CompileErrors> {
    hasher.update(field_tag);
    digest_u32(hasher, value.unwrap_or(1));
    Ok(())
}

pub(crate) fn canonical_primitive_name(
    primitive: &crate::StepPrimitive,
) -> Result<&'static str, CompileError> {
    match primitive {
        crate::StepPrimitive::Set { .. } => Ok("set"),
        crate::StepPrimitive::Save { .. } => Ok("save"),
        crate::StepPrimitive::Do { .. } => Ok("do"),
        crate::StepPrimitive::Choose { .. } => Ok("choose"),
        crate::StepPrimitive::ForEach { .. } => Ok("for_each"),
        crate::StepPrimitive::Together { .. } => Ok("together"),
        crate::StepPrimitive::Collect { .. } => Ok("collect"),
        crate::StepPrimitive::Aggregate { .. } => Ok("reduce"),
        crate::StepPrimitive::Repeat { .. } => Ok("repeat"),
        crate::StepPrimitive::Wait { .. } => Ok("wait"),
        crate::StepPrimitive::Ask { .. } => Ok("ask"),
        crate::StepPrimitive::Finish { .. } => Ok("finish"),
        _ => Err(CompileError::CanonicalYaml {
            category: "digest",
            message: "unknown step primitive variant cannot be canonicalized".into(),
        }),
    }
}

pub fn canonical_digest(source: &crate::WorkflowSource) -> Result<WorkflowDigest, CompileErrors> {
    validate_branch_counts(source)?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(DOMAIN_SOURCE);

    digest_string(&mut hasher, source.version())?;
    digest_string(&mut hasher, source.name())?;

    digest_trigger(&mut hasher, source.trigger())?;
    digest_inputs(&mut hasher, source)?;
    digest_vars(&mut hasher, source)?;
    digest_secrets(&mut hasher, source)?;

    hasher.update(b"steps:");
    digest_len(&mut hasher, source.steps().len())?;
    for step in source.steps() {
        digest_step(&mut hasher, step)?;
    }
    hasher.update(&[TAG_END]);

    digest_result_mapping(&mut hasher, source)?;

    Ok(WorkflowDigest::from_bytes(hasher.finalize().into()))
}

fn digest_step(hasher: &mut blake3::Hasher, step: &crate::StepAst) -> Result<(), CompileErrors> {
    part_05_digest_step::digest_step_at(hasher, step, 0)
}
