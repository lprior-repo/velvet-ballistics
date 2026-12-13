use crate::{StepAst, StepPrimitive};
use blake3::Hasher;

use crate::compute_compiled_digest;
use crate::mod_compile_lowering::part_05::digest_step_primitive;

mod choose_overflow;
mod choose_slots;
mod choose_validate;
mod collect;
mod digest_body;
mod digest_tco;
mod direct_collect;
mod direct_reduce;
mod slot;

fn collect_yaml_with_field(
    variable: &str,
    source: &str,
    pages: Option<u32>,
    items: Option<u32>,
    body_var: Option<&str>,
) -> Vec<u8> {
    let pages_str = pages.map(|p| format!("pages: {p}")).unwrap_or_default();
    let items_str = items.map(|i| format!("items: {i}")).unwrap_or_default();

    let body_content = if let Some(bv) = body_var {
        format!(
            r#"
    - id: body_step
      set:
        output: "{bv}"
        value: "1""#
        )
    } else {
        String::new()
    };

    format!(
        r#"version: velvet-ballistics/v1
name: test
when:
  manual: {{}}
steps:
  - id: collect_step
    collect:
      variable: "{variable}"
      source: "{source}"
      {pages_str}
      {items_str}{body_content}
  - id: done
    finish:
      result: 0
"#,
    )
    .into_bytes()
}

fn make_collect(
    variable: &str,
    source: &str,
    pages: Option<u32>,
    items: Option<u32>,
    body: Vec<StepAst>,
) -> StepPrimitive {
    StepPrimitive::Collect {
        variable: variable.to_string(),
        source: source.to_string(),
        pages,
        items,
        body,
    }
}

fn digest_primitive(primitive: &StepPrimitive) -> blake3::Hash {
    let mut hasher = Hasher::new();
    match digest_step_primitive(&mut hasher, primitive) {
        Ok(()) => hasher.finalize(),
        Err(error) => panic!("digest_step_primitive failed: {error:?}"),
    }
}

fn make_set_step(id: &str, output: &str, value: &str) -> StepAst {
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

fn make_reduce(variable: &str, input: &str, initial: &str, body: Vec<StepAst>) -> StepPrimitive {
    StepPrimitive::Aggregate {
        variable: variable.to_string(),
        input: input.to_string(),
        initial: initial.to_string(),
        body,
    }
}

use crate::mod_compile_lowering::part_01::{body_width, choose_width};
use crate::mod_compile_lowering::part_02::lower_canonical_choose;
use crate::mod_compile_lowering::part_05::slot_from_text;
use crate::mod_compile_lowering::part_06::lower_choose;
fn choose_body_set_step(id: &str, value: &str) -> crate::StepAst {
    crate::StepAst {
        id: id.to_string(),
        name: None,
        condition: None,
        primitive: crate::StepPrimitive::Set {
            output: id.to_string(),
            value: value.to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}

#[allow(dead_code)]

fn choose_body_do_step(id: &str, action: &str, input: &str) -> crate::StepAst {
    crate::StepAst {
        id: id.to_string(),
        name: None,
        condition: None,
        primitive: crate::StepPrimitive::Do {
            action: action.to_string(),
            input: input.to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}

fn try_digest_primitive(
    primitive: &StepPrimitive,
) -> Result<blake3::Hash, crate::mod_compile_errors::CompileErrors> {
    let mut hasher = Hasher::new();
    digest_step_primitive(&mut hasher, primitive)?;
    Ok(hasher.finalize())
}
