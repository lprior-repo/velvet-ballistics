use super::{Check, writer};
use std::{fs, path::Path};
use syn::{ImplItem, Item, Stmt, parse_quote};

pub(super) fn method(path: &Path, name: &str) -> Result<Vec<Stmt>, Box<dyn std::error::Error>> {
    method_on(path, "Shard", name)
}

/// A comment changes nothing; any other attribute could replace or remove the method.
fn only_documented(attributes: &[syn::Attribute]) -> bool {
    attributes.iter().all(|item| item.path().is_ident("doc"))
}

pub(super) fn method_on(
    path: &Path,
    receiver: &str,
    name: &str,
) -> Result<Vec<Stmt>, Box<dyn std::error::Error>> {
    let ty = syn::parse_str::<syn::Type>(receiver)?;
    let file = syn::parse_file(&fs::read_to_string(path)?)?;
    let mut methods = file
        .items
        .into_iter()
        .filter_map(|item| match item {
            Item::Impl(block)
                if block.attrs.is_empty() && block.trait_.is_none() && *block.self_ty == ty =>
            {
                Some(block.items)
            }
            _ => None,
        })
        .flatten()
        .filter_map(|item| match item {
            ImplItem::Fn(method) if only_documented(&method.attrs) && method.sig.ident == name => {
                Some(method.block.stmts)
            }
            _ => None,
        });
    let statements = methods
        .next()
        .ok_or_else(|| format!("missing {receiver}::{name}"))?;
    if methods.next().is_some() {
        return Err(format!("duplicate {receiver}::{name}").into());
    }
    Ok(statements)
}

pub(super) fn check(caller: &Path, proof: &str) -> Check {
    let parent = syn::parse_file(&fs::read_to_string(caller)?)?;
    let binding: Item = parse_quote!(
        #[path = "../../crates/vb_runtime/src/shard/lifecycle/terminal.rs"]
        mod terminal;
    );
    if !writer::external_module(&parent, "terminal")
        || !parent
            .items
            .contains(&parse_quote!(include!("lifecycle/chunk_002_run_control.rs");))
        || !parent
            .items
            .contains(&parse_quote!(include!("lifecycle/chunk_004.rs");))
        || !syn::parse_file(proof)?.items.contains(&binding)
    {
        return Err("ERROR: terminal module mismatch".into());
    }
    let lifecycle = caller.with_extension("");
    let control = lifecycle.join("chunk_002_run_control.rs");
    let decision: syn::Block = parse_quote!({
        let live = self.run_state_contains(run);
        match terminal::decide(live, !live && self.terminal_runs_contains(run)) {
            terminal::Decision::Missing => return Err(RuntimeError::RunNotFound),
            terminal::Decision::AlreadyTerminal => {
                self.discard_journal_sequence(run);
                return Ok(());
            }
            terminal::Decision::Commit => self.reserve_cancel_kill_terminalization(run)?,
        }
        let attempt = self
            .run_state_get(run)
            .map(|state| state.run_attempt.get())
            .ok_or(RuntimeError::RunNotFound)?;
        let trace = match command {
            StopCommand::Cancel(reason) => {
                self.append_cancel_terminal_events(run, reason, attempt)?;
                TraceEvent::RunCancelled { run }
            }
            StopCommand::Kill => {
                self.append_kill_terminal_events(run, attempt)?;
                TraceEvent::RunKilled { run }
            }
        };
        self.finish_stopped_run(run, trace)
    });
    let finish: syn::Block = parse_quote!({
        self.checked_out_run_insert(run)?;
        self.clear_pending_ask_authority(run);
        self.retire_run_gates(run);
        let _removed_timer = self.pending_timer_remove(run);
        let Some(state) = self.run_state_remove(run) else {
            self.checked_out_run_remove(run);
            return Err(RuntimeError::RunNotFound);
        };
        self.add_executed_step_delta(run, state.frame.executed());
        self.release_state_quota(run)?;
        self.release_frame(state.frame);
        self.terminal_runs_insert(run)?;
        self.runtime_state_remove(run);
        self.counters.inc_failed();
        self.trace_ring.push(trace);
        self.clear_executed_step_accounting(run);
        self.fencing_tokens.remove(run);
        self.discard_journal_sequence(run);
        Ok(())
    });
    let cancel: syn::Block = parse_quote!({ self.stop_run(run, StopCommand::Cancel(reason)) });
    let kill: syn::Block = parse_quote!({ self.stop_run(run, StopCommand::Kill) });
    if method(&control, "stop_run")? != decision.stmts
        || method(&control, "finish_stopped_run")? != finish.stmts
        || method(&control, "handle_cancel")? != cancel.stmts
        || method(&control, "handle_kill")? != kill.stmts
    {
        return Err("ERROR: terminal decision wiring mismatch".into());
    }
    let events = lifecycle.join("chunk_004.rs");
    let reserve: syn::Block = parse_quote!({
        self.reserve_checked_out_run_slot(run)?;
        self.reserve_terminal_run_slot(run)
    });
    let cancelled: syn::Block = parse_quote!({
        self.append_terminal_events_with_pending_action(
            run,
            RuntimeJournalEvent::RunCancelled {
                run,
                reason,
                attempt,
            },
        )
    });
    let killed: syn::Block = parse_quote!({
        self.append_terminal_events_with_pending_action(
            run,
            RuntimeJournalEvent::RunKilled { run, attempt },
        )
    });
    if method(&events, "reserve_cancel_kill_terminalization")? != reserve.stmts
        || method(&events, "append_cancel_terminal_events")? != cancelled.stmts
        || method(&events, "append_kill_terminal_events")? != killed.stmts
    {
        return Err("ERROR: terminal reservation or event mismatch".into());
    }
    let batch = method(&events, "append_terminal_events_with_pending_action")?;
    let expected: syn::Block = parse_quote!({
        let pending = self.pending_action_get(run).map(|ticket| {
            let abandoned = RuntimeJournalEvent::ActionAbandoned { ticket };
            (ticket.run == run, abandoned)
        });
        match terminal::batch(pending, terminal) {
            terminal::Batch::Foreign => Err(RuntimeError::InvalidActionCompletion),
            terminal::Batch::Single(event) => self.record_command_journal_events(run, [event]),
            terminal::Batch::Pair(first, last) => {
                self.record_command_journal_events(run, [first, last])
            }
        }
    });
    if batch != expected.stmts {
        return Err("ERROR: terminal batch wiring mismatch".into());
    }
    Ok(())
}
