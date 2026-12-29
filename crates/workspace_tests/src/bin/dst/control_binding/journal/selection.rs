use super::{Path, parse_source};
use syn::{Item, parse_quote};

pub(super) fn load(root: &Path) -> Result<syn::File, String> {
    let parent = parse_source(root, "crates/vb_storage/src/recovery/replay/mod.rs")?;
    let core = parse_source(root, "crates/vb_storage/src/recovery/replay/core.rs")?;
    let dispatch = parse_source(
        root,
        "crates/vb_storage/src/recovery/replay/core/dispatch.rs",
    )?;
    let fallback = parse_source(root, "crates/vb_storage/src/recovery/replay/fallback.rs")?;
    module(
        &parent,
        "core",
        parse_quote!(
            pub mod core;
        ),
    )?;
    module(
        &parent,
        "fallback",
        parse_quote!(
            mod fallback;
        ),
    )?;
    module(
        &core,
        "dispatch",
        parse_quote!(
            mod dispatch;
        ),
    )?;
    let import: Item = parse_quote!(
        use dispatch::dispatch_replay_event;
    );
    if core.items.iter().filter(|i| **i == import).count() != 1 {
        return Err("unbound replay dispatcher import".into());
    }
    bind(&core, caller())?;
    bind(&dispatch, redrive())?;
    bind(&fallback, lane_fallback())?;
    Ok(dispatch)
}

fn module(file: &syn::File, name: &str, expected: Item) -> Result<(), String> {
    let mut matches = file
        .items
        .iter()
        .filter(|i| matches!(i, Item::Mod(m) if m.ident == name));
    if matches.next() != Some(&expected) || matches.next().is_some() {
        return Err(format!("unbound replay module {name}"));
    }
    Ok(())
}

fn bind(file: &syn::File, expected: syn::ItemFn) -> Result<(), String> {
    let name = &expected.sig.ident;
    let mut functions = file.items.iter().filter_map(|i| match i {
        Item::Fn(f) if f.sig.ident == *name => Some(f),
        _ => None,
    });
    let Some(found) = functions.next() else {
        return Err(format!("missing {name}"));
    };
    if functions.next().is_some()
        || found.sig != expected.sig
        || found.block != expected.block
        || found.attrs.iter().any(|a| !a.path().is_ident("doc"))
    {
        return Err(format!("unbound replay function {name}"));
    }
    Ok(())
}

// Reviewed syntax contracts: dispatch only after stale filtering, and both
// exceptional plan edges require evidence tied to the current invocation.
fn caller() -> syn::ItemFn {
    parse_quote! {
        fn replay_events_in_order(
            events: &[JournalEvent],
            tracker: &mut ActionReplayTracker,
            require_schedule: bool,
            order: StepOrder<'_>,
            expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
        ) -> RecoveryResult<Vec<JournalEvent>> {
            validate_contiguous_sequences(events)?;
            let max_attempt = run_attempt(events);
            let mut replayed = Vec::new();
            let mut last_step: Option<StepIdx> = None;
            let plan = match order {
                StepOrder::Plan(plan) => Some(plan),
                StepOrder::Monotonic => None,
            };
            for (index, event) in events.iter().enumerate() {
                let (prefix, _) = events.split_at(index);
                tracker.observe_new_invocation(prefix, event, plan);
                if replay_attempt_is_stale(event.attempt(), max_attempt) {
                    if let (Some(plan), JournalEvent::ActionScheduledTicket { ticket, .. }) = (plan, event)
                        && ticket.attempt > 1
                        && plan
                            .node(ticket.step)
                            .and_then(|node| node.retry)
                            .is_some_and(|p| p.delay_ms == 0)
                        && let Some(JournalEvent::StepStarted { step, attempt, .. }) = prefix
                            .iter()
                            .rev()
                            .find(|row| !crate::recovery::complete_scalar::keeps_position(row))
                        && *step == ticket.step
                        && *attempt != ticket.run_attempt
                    {
                        return Err(RecoveryError::ReplayDivergence {
                            step: ticket.step,
                            detail: "immediate retry differs from restart run attempt".into(),
                        });
                    }
                    replayed.push(event.clone());
                    continue;
                }
                last_step = dispatch_replay_event(
                    prefix,
                    event,
                    tracker,
                    require_schedule,
                    order,
                    last_step,
                    expected_action_abi_digests,
                )?;
                replayed.push(event.clone());
            }
            Ok(replayed)
        }
    }
}

fn redrive() -> syn::ItemFn {
    parse_quote! {
        fn replay_redrive_start(
            prefix: &[JournalEvent],
            plan: &CompiledWorkflow,
            run: RunId,
            attempt: u16,
            step: StepIdx,
        ) -> RecoveryResult<Option<StepIdx>> {
            if let [
                prior @ ..,
                JournalEvent::RunFailedEvent {
                    run: failed,
                    attempt: previous,
                    ..
                },
                JournalEvent::RetryCheckpoint {
                    run: owner,
                    attempt: next,
                    step: target,
                    payload_digest,
                    payload,
                    ..
                },
            ] = prefix
                && *failed == run
                && *owner == run
                && *next == attempt
                && previous.checked_add(1) == Some(attempt)
                && *target == step
                && plan.node(step).is_some()
                && blake3::hash(payload).as_bytes() == payload_digest
                && prior.iter().rev().find_map(|row| match row {
                    JournalEvent::StepStarted {
                        run, step, attempt, ..
                    } => Some((*run, *step, *attempt)),
                    _ => None,
                }) == Some((run, step, *previous))
            {
                return Ok(Some(step));
            }
            Err(RecoveryError::ReplayDivergence {
                step,
                detail: "retry start does not match the failed step and checkpoint".to_owned(),
            })
        }
    }
}

fn lane_fallback() -> syn::ItemFn {
    parse_quote! {
        pub(super) fn allows(
            plan: &CompiledWorkflow,
            previous: StepIdx,
            prefix: &[JournalEvent],
            event: &JournalEvent,
        ) -> bool {
            let [
                ..,
                started @ JournalEvent::StepStarted { step, .. },
                failed @ JournalEvent::StepFailed { step: source, .. },
            ] = prefix
            else {
                return false;
            };
            let JournalEvent::StepStarted { step: next, .. } = event else {
                return false;
            };
            *step == previous
                && *source == previous
                && started.run_id() == event.run_id()
                && failed.run_id() == event.run_id()
                && started.attempt() == event.attempt()
                && failed.attempt() == event.attempt()
                && first_success_fallback(plan, previous) == Some(*next)
        }
    }
}
