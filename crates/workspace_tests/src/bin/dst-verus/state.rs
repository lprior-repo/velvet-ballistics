use super::{Check, terminal, writer};
use std::{fs, path::Path};

pub(super) fn frame(caller: &Path, proof: &str) -> Check {
    let parent = syn::parse_file(&fs::read_to_string(caller)?)?;
    let include: syn::Item = syn::parse_quote!(include!("frame/parts/impl_004_state_machines.rs"););
    let export: syn::Item = syn::parse_quote!(
        pub use transition::{StepState, is_valid_step_state_transition};
    );
    if !writer::external_module(&parent, "transition")
        || !writer::external_module(&parent, "handled_failure_rearm")
        || !writer::external_module(&parent, "rearm_bounds")
        || !parent.items.contains(&include)
        || !parent.items.contains(&export)
    {
        return Err("ERROR: frame module mismatch".into());
    }
    let part = caller
        .with_extension("")
        .join("parts/impl_004_state_machines.rs");
    let file = syn::parse_file(&fs::read_to_string(part)?)?;
    let expected: syn::ImplItem = syn::parse_quote! {
        pub(crate) fn write_step_state(&mut self, step: StepIdx, state: StepState) -> CoreResult<()> {
            let Some(current) = self.states.get_mut(step.as_usize()) else {
                return Err(CoreError::StepStateOutOfBounds { step });
            };
            if transition::mark(current, state) {
                Ok(())
            } else {
                Err(CoreError::InternalInvariantViolation {
                    reason: crate::errors::InvariantKind::InvalidStateTransition,
                })
            }
        }
    };
    if !matches!(file.items.as_slice(), [syn::Item::Impl(block)]
        if block.attrs.is_empty() && block.trait_.is_none()
        && *block.self_ty == syn::parse_quote!(RunFrame) && block.items.contains(&expected))
    {
        return Err("ERROR: frame mark wiring mismatch".into());
    }
    let binding: syn::Item = syn::parse_quote! {
        #[path = "../../crates/vb_core/src/frame/transition.rs"]
        pub mod transition;
    };
    let proof = syn::parse_file(proof)?;
    if !proof.items.contains(&binding) {
        return Err("ERROR: frame proof path mismatch".into());
    }
    Ok(())
}

pub(super) fn runtime(shard: &Path, proof: &str) -> Check {
    let parent = syn::parse_file(&fs::read_to_string(shard)?)?;
    let root = shard.parent().ok_or("missing shard directory")?;
    let types = syn::parse_file(&fs::read_to_string(root.join("types.rs"))?)?;
    let binding = syn::parse_quote! {
        #[path = "../../crates/vb_runtime/src/shard/types/runtime_state.rs"]
        pub mod runtime_state;
    };
    if !writer::external_module(&parent, "types")
        || !writer::external_module(&parent, "transitions")
        || !types
            .items
            .contains(&syn::parse_quote!(include!("types/runtime_state.rs");))
        || !syn::parse_file(proof)?.items.contains(&binding)
    {
        return Err("ERROR: runtime event module mismatch".into());
    }
    let apply: syn::Block = syn::parse_quote!({
        match event.target() {
            Some(state) => {
                self.runtime_state_insert(run, state)?;
            }
            None => self.runtime_state_terminal_clear(run),
        }
        #[cfg(all(test, not(kani)))]
        record_applied(run, event);
        Ok(())
    });
    if terminal::method(&root.join("transitions.rs"), "apply")? != apply.stmts {
        return Err("ERROR: runtime event target wiring mismatch".into());
    }
    Ok(())
}

pub(super) fn direct(label: &str, caller: &Path, proof: &str) -> Check {
    let root = caller.parent().ok_or("missing crate source directory")?;
    let lib = syn::parse_file(&fs::read_to_string(caller)?)?;
    let (module, binding, export): (_, syn::Item, syn::Item) = match label {
        "taint" => (
            "taint",
            syn::parse_quote! {
                #[path = "../../crates/vb_core/src/value/taint.rs"]
                mod production;
            },
            syn::parse_quote!(
                pub use taint::{SlotCell, Taint, carries_secret, join_taint};
            ),
        ),
        "recovery" => (
            "unsupported",
            syn::parse_quote! {
                #[path = "../../crates/vb_storage/src/recovery/types/unsupported.rs"]
                mod production;
            },
            syn::parse_quote!(
                pub use unsupported::{RecoveryCannotResumeState, UnsupportedRecoveryState};
            ),
        ),
        _ => return Err("unknown direct proof".into()),
    };
    let parent = if label == "taint" {
        if !writer::external_module(&lib, "value")
            || !lib.items.contains(&syn::parse_quote!(
                pub use value::{ConstValue, FiniteF64, SlotCell, SlotValue, Taint, join_taint};
            ))
        {
            return Err("ERROR: value module mismatch".into());
        }
        root.join("value.rs")
    } else {
        let recovery = syn::parse_file(&fs::read_to_string(root.join("recovery/mod.rs"))?)?;
        if !writer::external_module(&lib, "recovery")
            || !writer::external_module(&recovery, "types")
        {
            return Err("ERROR: recovery module mismatch".into());
        }
        root.join("recovery/types/mod.rs")
    };
    let parent = syn::parse_file(&fs::read_to_string(parent)?)?;
    if !writer::external_module(&parent, module)
        || !parent.items.contains(&export)
        || !syn::parse_file(proof)?.items.contains(&binding)
    {
        return Err(format!("ERROR: {label} proof binding mismatch").into());
    }
    Ok(())
}
