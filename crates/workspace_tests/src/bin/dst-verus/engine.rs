use super::{Check, writer};
use std::{fs, path::Path};

pub(super) fn step_budget(caller: &Path, proof: &str) -> Check {
    let engine = caller.parent().ok_or("missing engine source")?;
    let core = engine.parent().ok_or("missing core source")?;
    let signals = syn::parse_file(&fs::read_to_string(caller)?)?;
    let root = syn::parse_file(&fs::read_to_string(core.join("lib.rs"))?)?;
    let exports = syn::parse_file(&fs::read_to_string(engine.with_extension("rs"))?)?;
    let binding: syn::Item = syn::parse_quote!(
        #[path = "../../crates/vb_core/src/engine/signals/budget.rs"]
        mod budget;
    );
    if !writer::external_module(&root, "engine")
        || !writer::external_module(&exports, "signals")
        || !writer::external_module(&signals, "budget")
        || !syn::parse_file(proof)?.items.contains(&binding)
        || !exports.items.contains(&syn::parse_quote!(
            pub use signals::{EngineSignal, LaneRearm, StepBudget, lane_rearm};
        ))
    {
        return Err("ERROR: step budget module mismatch".into());
    }
    let expected: syn::ItemImpl = syn::parse_quote! { impl StepBudget {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self { remaining: budget::capped(value, MAX_STEP_BUDGET), }
    }

    pub fn try_take(&mut self) -> Result<bool, EngineError> {
        budget::take(&mut self.remaining, MAX_STEP_BUDGET).ok_or(EngineError::StepCounterOverflow)
    }

    #[must_use]
    pub const fn remaining(&self) -> u64 { self.remaining }
    }};
    let methods = signals
        .items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Impl(block)
                if block.attrs.is_empty()
                    && block.trait_.is_none()
                    && block.self_ty == expected.self_ty =>
            {
                Some(&block.items)
            }
            _ => None,
        })
        .flatten()
        .collect::<Vec<_>>();
    if expected.items.iter().any(|item| !methods.contains(&item)) {
        return Err("ERROR: step budget wiring mismatch".into());
    }
    Ok(())
}

pub(super) fn signal_mark(caller: &Path, proof: &str) -> Check {
    let engine = caller.parent().ok_or("missing engine source")?;
    let signals = syn::parse_file(&fs::read_to_string(engine.join("signals.rs"))?)?;
    let exports = syn::parse_file(&fs::read_to_string(engine.with_extension("rs"))?)?;
    let step = syn::parse_file(&fs::read_to_string(caller)?)?;
    let proof = syn::parse_file(proof)?;
    let include = syn::parse_quote!(include!("signals/outcome.rs"););
    let binding = syn::parse_quote!(
        #[path = "../../crates/vb_core/src/engine/signals/outcome.rs"]
        mod outcome;
    );
    if !writer::external_module(&exports, "step")
        || !signals.items.contains(&include)
        || !proof.items.contains(&binding)
        || !proof.items.contains(&syn::parse_quote!(
            mod frame_marks;
        ))
        || !proof.items.contains(&syn::parse_quote!(
            pub use frame_marks::transition as frame;
        ))
    {
        return Err("ERROR: signal source mismatch".into());
    }
    let runtime = syn::parse_file(&fs::read_to_string(
        engine.join("../../../vb_runtime/src/engine/helpers.rs"),
    )?)?;
    if !records_requested_mark(&step)
        || !step_once_records_its_mark(&step)
        || !runtime_records_requested_mark(&runtime)
    {
        return Err("ERROR: signal mark wiring mismatch".into());
    }
    Ok(())
}

fn only_function<'a>(file: &'a syn::File, name: &str) -> Option<&'a syn::ItemFn> {
    let mut found = file.items.iter().filter_map(|item| match item {
        syn::Item::Fn(f)
            if f.sig.ident == name && !f.attrs.iter().any(|a| a.path().is_ident("cfg")) =>
        {
            Some(f)
        }
        _ => None,
    });
    let function = found.next()?;
    found.next().is_none().then_some(function)
}

/// The one place a frame takes the state that the proved function requests.
fn records_requested_mark(step: &syn::File) -> bool {
    let body: syn::Block = syn::parse_quote!({
        match super::signals::requested_mark(signal) {
            Some(state) => run.write_step_state(step, state),
            None => Ok(()),
        }
    });
    only_function(step, "record_requested_mark").is_some_and(|f| *f.block == body)
}

fn step_once_records_its_mark(step: &syn::File) -> bool {
    let mark: syn::Stmt = syn::parse_quote!(record_requested_mark(run, pc, &signal)?;);
    let end: syn::Expr = syn::parse_quote!(Ok(signal));
    only_function(step, "step_once").is_some_and(|f| {
        matches!(f.block.stmts.as_slice(),
            [.., found, syn::Stmt::Expr(result, None)] if *found == mark && *result == end)
    })
}

/// The runtime's drive loop goes through the same function.
fn runtime_records_requested_mark(helpers: &syn::File) -> bool {
    let body: syn::Block = syn::parse_quote!({
        let engine = engine_signal(signal)?;
        record_requested_mark(run, step, &engine).map_err(RuntimeEngineError::Core)
    });
    only_function(helpers, "mark_step_after_signal").is_some_and(|f| *f.block == body)
}
