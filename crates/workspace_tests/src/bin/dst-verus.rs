#![forbid(unsafe_code)]

#[path = "dst-verus/identity.rs"]
mod identity;
#[path = "dst-verus/kernel.rs"]
mod kernel;
#[path = "dst-verus/replay_tracker.rs"]
mod replay_tracker;
#[path = "dst-verus/retry.rs"]
mod retry;
#[path = "dst-verus/terminal.rs"]
mod terminal;
#[path = "dst-verus/timer.rs"]
mod timer;
#[path = "dst-verus/writer.rs"]
mod writer;

use quote::quote;
use serde::Deserialize;
use std::io::Write;
use std::{collections::BTreeMap, fs, io, path::Path, process::ExitCode};

type Check = Result<(), Box<dyn std::error::Error>>;

fn proof_body(
    text: &str,
    binding: syn::Item,
    label: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let file = syn::parse_file(text)?;
    if let [module, imports @ .., syn::Item::Macro(body)] = file.items.as_slice()
        && file.attrs.is_empty()
        && *module == binding
        && imports
            .iter()
            .all(|item| matches!(item, syn::Item::Use(u) if u.attrs.is_empty()))
        && body.attrs.is_empty()
        && body.mac.path.is_ident("verus")
    {
        return Ok(body.mac.tokens.to_string());
    }
    Err(format!("ERROR: {label} proof path mismatch").into())
}

fn wired(file: &syn::File, expected: &str) -> Result<bool, syn::Error> {
    let function: syn::ItemFn = syn::parse_str(expected)?;
    let mut items = file.items.iter().filter_map(|item| match item {
        syn::Item::Fn(f) if f.sig.ident == function.sig.ident => Some(f),
        _ => None,
    });
    Ok(items.next() == Some(&function) && items.next().is_none())
}

fn queue(source: &str, proof: &str) -> Check {
    let file = syn::parse_file(source)?;
    if !writer::external_module(&file, "selection") {
        return Err("ERROR: queue writer path override".into());
    }
    if !file.items.contains(&syn::parse_quote!(
        use self::selection::{Selection, select_group};
    )) {
        return Err("ERROR: queue selection import mismatch".into());
    }
    let expected = "
pub(super) fn selected_flush_len(
    state: &JournalWriterQueueState,
    batch_size: usize,
) -> Result<usize, JournalError> {
    let mut selected = 0usize;
    while selected < batch_size {
        let Some(item) = state.pending.get(selected) else {
            break;
        };
        let span = queued_event_span(item)?;
        match select_group(selected, span, state.pending.len(), batch_size) {
            Selection::Overflow => return Err(JournalError::QueueCapacity),
            Selection::Invalid => return Err(JournalError::WriteLockPoisoned),
            Selection::Stop => break,
            Selection::Advance(candidate) => selected = candidate,
        }
    }
    Ok(selected)
}
";
    if !wired(&file, expected)? {
        return Err("ERROR: queue selection wiring mismatch".into());
    }
    let target = syn::parse_quote! {
        #[path = "../../crates/vb_storage/src/queue/writer/group/selection.rs"]
        mod selection;
    };
    let body = proof_body(proof, target, "queue")?;
    let call = quote!(let result = selection::select_group(0, span, pending, 1););
    if body.matches(&call.to_string()).count() != 1 {
        return Err("ERROR: queue proof call mismatch".into());
    }
    Ok(())
}

fn reservation(source: &str, proof: &str) -> Check {
    let file = syn::parse_file(source)?;
    if !writer::external_module(&file, "dimension") {
        return Err("ERROR: reservation production path mismatch".into());
    }
    for (name, error) in [("add_dim", "Overflow"), ("sub_dim", "Underflow")] {
        let expected = format!(
            "
        pub(super) fn {name}(
            current: u64,
            requested: u64,
            resource: &'static str,
        ) -> Result<u64, AggregateBudgetError> {{
            dimension::{name}(
                current,
                requested,
                AggregateBudgetError::{error} {{ resource }},
            )
        }}
"
        );
        if !wired(&file, &expected)? {
            return Err("ERROR: reservation wiring mismatch".into());
        }
    }
    let capacity = "
    pub(super) fn check_capacity(
        resource: &'static str,
        requested: u64,
        available: u64,
    ) -> Result<(), AggregateBudgetError> {
        if !dimension::fits(requested, available) {
            Err(AggregateBudgetError::CapacityExceeded {
                resource,
                requested,
                available,
            })
        } else {
            Ok(())
        }
    }
";
    if !wired(&file, capacity)? {
        return Err("ERROR: reservation wiring mismatch".into());
    }
    let target = syn::parse_quote! {
        #[path = "../../crates/vb_core/src/budget/dimension.rs"]
        mod dimension;
    };
    let body = proof_body(proof, target, "reservation")?;
    let calls = [
        quote!(match dimension::add_dim(current, requested, ())),
        quote!(Ok(total) if dimension::fits(total, limit) => (true, total)),
        quote!(let (accepted, total) = reserve(current, requested, limit);),
        quote!(dimension::sub_dim(total, requested, ())),
    ];
    if calls
        .iter()
        .any(|call| body.matches(&call.to_string()).count() != 1)
    {
        return Err("ERROR: reservation proof call mismatch".into());
    }
    Ok(())
}

/// The walk over handlers asks the proved `chain_step`; the write puts the step to Pending.
fn handler_walk_is_bound(rearm: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    let walk: syn::Block = syn::parse_quote!({
        let mut current = failed;
        for _ in 0..plan.node_count() {
            let Some(handler) = plan
                .node(current)
                .and_then(|node| node.routing.error.handler())
            else {
                return Ok(false);
            };
            match chain_step(owns(current, handler), self.step_state(handler)?) {
                ChainStep::Recovered => return Ok(true),
                ChainStep::Follow => current = handler,
                ChainStep::Unrecovered => return Ok(false),
            }
        }
        Ok(false)
    });
    let write: syn::Block = syn::parse_quote!({
        let state = self
            .states
            .get_mut(step.as_usize())
            .ok_or(CoreError::StepStateOutOfBounds { step })?;
        *state = StepState::Pending;
        Ok(())
    });
    Ok(
        terminal::method_on(rearm, "RunFrame", "recovered_by_handler")? == walk.stmts
            && terminal::method_on(rearm, "RunFrame", "rearm")? == write.stmts,
    )
}

fn frame(caller: &Path, proof: &str) -> Check {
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
    let rearm = caller.with_extension("").join("handled_failure_rearm.rs");
    let validation = terminal::method_on(&rearm, "RunFrame", "validate_handled_failure_rearm")?;
    let owner: syn::Stmt = syn::parse_quote! {
        if self.pc() != region.body()
            || self.step_state(region.start())? != StepState::Succeeded
            || self.step_state(control)? != StepState::Succeeded
            || !super::rearm_bounds::owns_failure(region.body().get(), failed.get(), control.get())
            || self.step_state(failed)? != StepState::Failed
        {
            return Err(unauthorized());
        }
    };
    let expected_validation: syn::Block = syn::parse_quote!({
        let Some(region) = plan.loop_region(control) else {
            return Err(unauthorized());
        };
        #owner
        let recovered = self.recovered_by_handler(plan, failed, |step, handler| {
            super::rearm_bounds::advances(step.get(), handler.get(), control.get())
        })?;
        if recovered {
            Ok(())
        } else {
            Err(unauthorized())
        }
    });
    let expected_mutation: syn::Block = syn::parse_quote!({
        self.validate_handled_failure_rearm(plan, control, failed)?;
        self.rearm(failed)
    });
    if validation != expected_validation.stmts
        || terminal::method_on(&rearm, "RunFrame", "rearm_handled_failure")?
            != expected_mutation.stmts
        || !handler_walk_is_bound(&rearm)?
    {
        return Err("ERROR: frame rearm guard wiring mismatch".into());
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

fn runtime(shard: &Path, proof: &str) -> Check {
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

fn direct(label: &str, caller: &Path, proof: &str) -> Check {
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
                pub use taint::{SlotCell, Taint, join_taint};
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

fn step_budget(caller: &Path, proof: &str) -> Check {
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

fn signal_mark(caller: &Path, proof: &str) -> Check {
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

fn payload_limit(caller: &Path, proof: &str) -> Check {
    let root = caller.parent().ok_or("missing IPC directory")?;
    let lib = syn::parse_file(&fs::read_to_string(root.join("lib.rs"))?)?;
    let bounded = syn::parse_file(&fs::read_to_string(caller)?)?;
    let binding = syn::parse_quote! {
        #[path = "../../crates/vb_ipc/src/bounded/limits.rs"]
        mod limits;
    };
    proof_body(proof, binding, "payload")?;
    let expected: syn::Block = syn::parse_quote!({
        limits::check(payload.len(), max.get())
            .map_err(|(actual, limit)| IpcError::PayloadTooLarge { actual, limit })?;
        Ok(Self(payload))
    });
    if !writer::external_module(&lib, "bounded")
        || !writer::external_module(&bounded, "limits")
        || terminal::method_on(caller, "BoundedPayload", "new")? != expected.stmts
    {
        return Err("ERROR: payload limit wiring mismatch".into());
    }
    Ok(())
}

fn source(label: &str, caller: &str, proof: &str, body: &str) -> Check {
    for file in [caller, proof, body] {
        if !Path::new(file).is_file() {
            return Err(format!("ERROR: missing {label} source {file}").into());
        }
    }
    let source = fs::read_to_string(proof)?;
    match label {
        "payload" => payload_limit(Path::new(caller), &source),
        "queue" => queue(&fs::read_to_string(caller)?, &source),
        "reservation" => reservation(&fs::read_to_string(caller)?, &source),
        "timer" => timer::check(Path::new(caller), &source),
        "frame" => frame(Path::new(caller), &source),
        "terminal" => terminal::check(Path::new(caller), &source),
        "runtime" => runtime(Path::new(caller), &source),
        "retry" => retry::check(Path::new(caller), &source),
        "retry_identity" => retry::identity(Path::new(caller), &source),
        "replay_tracker" => {
            replay_tracker::check(Path::new(caller), Path::new(proof), Path::new(body))
        }
        "signal_mark" => signal_mark(Path::new(caller), &source),
        "step_budget" => step_budget(Path::new(caller), &source),
        "identity" => identity::check(Path::new(caller), &source),
        "kernel" => kernel::check(Path::new(caller), Path::new(proof), Path::new(body)),
        "taint" | "recovery" => direct(label, Path::new(caller), &source),
        _ => Err("unknown source label".into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Report {
    verification_results: Status,
    func_details: Option<BTreeMap<String, serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Status {
    success: bool,
    is_verifying_entire_crate: bool,
    encountered_error: Option<bool>,
    encountered_vir_error: bool,
    errors: usize,
    verified: usize,
}

fn report(label: &str, proof: &str, names: &[String]) -> Check {
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let stem = Path::new(proof)
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid proof path")?;
    let details = report.func_details.ok_or("missing func-details")?;
    if status.success
        && status.is_verifying_entire_crate
        && status.encountered_error == Some(false)
        && !status.encountered_vir_error
        && status.errors == 0
        && status.verified >= names.len()
        && !names.is_empty()
        && names
            .iter()
            .all(|name| details.contains_key(&format!("{stem}::{name}")))
    {
        Ok(())
    } else {
        Err(format!("Incomplete {label} production verification").into())
    }
}

fn postcondition_at(diagnostic: &str, body: &str) -> bool {
    let marker = format!("{body}:");
    let mut lines = diagnostic.lines();
    while let Some(message) = lines.next() {
        if message != "error: postcondition not satisfied" {
            continue;
        }
        let Some(location) = lines
            .next()
            .and_then(|line| line.trim().strip_prefix("--> "))
        else {
            continue;
        };
        let Some((parent, _)) = location.rsplit_once(&marker) else {
            continue;
        };
        if !parent.is_empty() && !parent.ends_with('/') {
            continue;
        }
        if !body.ends_with("/queue_crash.rs") {
            return true;
        }
        if lines
            .clone()
            .take_while(|line| !line.is_empty())
            .any(|line| line.contains("pub proof fn mixed_run_projection("))
        {
            return true;
        }
    }
    false
}
fn failure(body: &str) -> Check {
    let diagnostic = fs::read_to_string("failure.log")?;
    if !postcondition_at(&diagnostic, body) {
        return Err(diagnostic.into());
    }
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let expected = if body.ends_with("/recovery/retry_identity_kernel.rs") {
        1
    } else if body.ends_with("/admission/identity.rs") || body.ends_with("/bounded/limits.rs") {
        2
    } else if body.ends_with("/lifecycle/terminal.rs") {
        3
    } else if body.ends_with("/dimension.rs")
        || body.ends_with("/action/retry.rs")
        || body.ends_with("/signals/budget.rs")
    {
        4
    } else if body.ends_with("/shard/timer_authority.rs") {
        5
    } else if body.ends_with("/types/runtime_state.rs") {
        7
    } else if body.ends_with("/types/unsupported.rs") {
        19
    } else if body.ends_with("/value/taint.rs") {
        13
    } else {
        6
    };
    if !status.success
        && !status.encountered_vir_error
        && status.errors == 1
        && status.is_verifying_entire_crate
        && status.verified == expected
    {
        Ok(())
    } else {
        Err(format!(
            "Expected one failed postcondition and {expected} verified in {body}, got {} errors and {} verified",
            status.errors, status.verified
        ).into())
    }
}

fn run(args: &[String]) -> Check {
    match args {
        [cmd, queue, parent, flush] if cmd == "writer" => {
            writer::check(queue.as_ref(), parent.as_ref(), flush.as_ref())
        }
        [cmd, label, caller, proof, body] if cmd == "source" => source(label, caller, proof, body),
        [cmd, label, proof, names @ ..] if cmd == "report" => report(label, proof, names),
        [cmd, body] if cmd == "failure" => failure(body),
        _ => Err("invalid dst-verus arguments".into()),
    }
}

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr().lock(), "{error}").unwrap_or_default();
            ExitCode::FAILURE
        }
    }
}
