use super::{Check, terminal, writer};
use std::{fs, path::Path};
use syn::{Item, parse_quote};

fn body(file: &syn::File, name: &str, expected: syn::Block) -> Check {
    let mut functions = file.items.iter().filter_map(|item| match item {
        Item::Fn(f) if f.sig.ident == name => Some(f),
        _ => None,
    });
    if !functions
        .next()
        .is_some_and(|f| f.attrs.is_empty() && *f.block == expected)
        || functions.next().is_some()
    {
        return Err(format!("ERROR: retry wiring mismatch in {name}").into());
    }
    Ok(())
}

pub(super) fn identity(caller: &Path, proof: &str) -> Check {
    let root = caller.parent().ok_or("missing recovery directory")?;
    let replay = root.join("types/replay.rs");
    let authority = syn::parse_file(&fs::read_to_string(caller)?)?;
    if !writer::external_module(
        &syn::parse_file(&fs::read_to_string(root.join("types/mod.rs"))?)?,
        "replay",
    ) || !syn::parse_file(&fs::read_to_string(&replay)?)?
        .items
        .contains(&parse_quote! {
            #[path = "../retry_authority.rs"]
            mod retry_authority;
        })
        || !authority.items.contains(&parse_quote! {
            #[path = "retry_identity_kernel.rs"]
            mod retry_identity_kernel;
        })
        || !syn::parse_file(proof)?.items.contains(&parse_quote! {
            #[path = "../../crates/vb_storage/src/recovery/retry_identity_kernel.rs"]
            mod production;
        })
    {
        return Err("ERROR: retry identity path mismatch".into());
    }
    body(
        &authority,
        "identity",
        parse_quote!({
            retry_identity_kernel::Identity {
                run: ticket.run.get(),
                incarnation: ticket.run_attempt,
                capacity: ticket.capacity,
                sequence: ticket.seq.get(),
                key: ticket.idempotency_key,
                fence: ticket.fencing_token,
                input: input.get(),
                output: output.get(),
            }
        }),
    )?;
    let expected: syn::Block = parse_quote!({
        let key = (ticket.action, ticket.step);
        let Some(next) = self.retry_attempts.get(&key).copied() else {
            return Ok(());
        };
        let old = self
            .scheduled_tickets
            .get(&key)
            .ok_or_else(|| invalid(ticket))?;
        if !retry_identity_kernel::accepts(
            self.failed.contains(&key),
            self.completed.contains(&key),
            ticket.attempt,
            next,
            identity(&ticket, input, output),
            identity(&old.ticket, old.input, old.output),
            old.action_abi_digest == abi,
        ) || !vb_core::action::action_ticket_has_valid_key(ticket)
        {
            return Err(invalid(ticket));
        }
        self.retry_attempts.remove(&key);
        self.failed.remove(&key);
        self.scheduled_tickets.remove(&key);
        Ok(())
    });
    let schedule = terminal::method_on(
        &replay,
        "ActionReplayTracker",
        "mark_scheduled_ticket_effect",
    )?;
    if terminal::method_on(caller, "ActionReplayTracker", "consume_retry")? != expected.stmts
        || schedule.get(1)
            != Some(&parse_quote!(self.consume_retry(ticket, input, output, action_abi_digest)?;))
    {
        return Err("ERROR: retry identity wiring mismatch".into());
    }
    Ok(())
}

pub(super) fn check(caller: &Path, proof: &str) -> Check {
    let read = |path: &Path| -> Result<syn::File, Box<dyn std::error::Error>> {
        Ok(syn::parse_file(&fs::read_to_string(path)?)?)
    };
    let crates = caller
        .ancestors()
        .nth(3)
        .ok_or("missing crates directory")?;
    let runtime = crates.join("vb_runtime/src");
    let shard = runtime.join("shard");
    let binding = parse_quote! {
        #[path = "../../crates/vb_core/src/action/retry.rs"]
        pub mod retry;
    };
    if !writer::external_module(&read(caller)?, "retry")
        || !syn::parse_file(proof)?.items.contains(&binding)
        || !read(&shard.join("lifecycle.rs"))?
            .items
            .contains(&parse_quote!(include!("lifecycle/chunk_003.rs");))
        || !read(&shard.join("lifecycle/chunk_003.rs"))?
            .items
            .contains(&parse_quote!(include!("chunk_003_chunks/chunk_002_failure_preflight.rs");))
        || !writer::external_module(&read(&shard.join("helpers/mod.rs"))?, "retry")
        || !read(&runtime.join("runtime/recovery_product.rs"))?
            .items
            .contains(&parse_quote! {
                #[path = "recovery_product/immediate_retry.rs"]
                mod immediate_retry;
            })
    {
        return Err("ERROR: retry proof path mismatch".into());
    }
    let preflight = read(&shard.join("lifecycle/chunk_003_chunks/chunk_002_failure_preflight.rs"))?;
    body(
        &preflight,
        "preflight_retry_outcome",
        parse_quote!({
            if failure.retry_policy != VbCoreRetryPolicy::Retryable
                || !failure.code.is_transient()
                || !crate::shard::helpers::retry_metadata_exists(state, ticket.step)
            {
                return Ok(None);
            }
            let policy = crate::shard::helpers::retry_policy_after_action(state, ticket.step)?;
            validate_retry_attempt(ticket, policy.max_attempts)?;
            let current = action_attempt(state, ticket.step)?;
            let Some(next_attempt) =
                vb_core::action::retry::next_attempt(current, ticket.attempt, policy.max_attempts)
            else {
                return Ok(None);
            };
            validate_retry_apply(state, ticket.step)?;
            Ok(Some(retry_now_preflight(
                ticket,
                next_attempt,
                policy.base_delay_ms,
            )))
        }),
    )?;
    body(
        &preflight,
        "retry_now_preflight",
        parse_quote!({
            ActionFailurePreflight {
                ticket,
                outcome: ActionFailureOutcome::RetryNow,
                next_attempt,
                delay_ms,
                handler_pc: None,
                error_slot: None,
            }
        }),
    )?;
    body(
        &preflight,
        "validate_retry_attempt",
        parse_quote!({
            if !vb_core::action::retry::valid_ticket(ticket.attempt, max) {
                return Err(RuntimeError::AttemptBeyondMax {
                    attempt: ticket.attempt,
                    max,
                });
            }
            Ok(())
        }),
    )?;
    let helper = read(&shard.join("helpers/retry.rs"))?;
    body(
        &helper,
        "validate_retry_attempt",
        parse_quote!({
            if !vb_core::action::retry::valid_ticket(ticket.attempt, policy.max_attempts) {
                return Err(RuntimeError::AttemptBeyondMax {
                    attempt: ticket.attempt,
                    max: policy.max_attempts,
                });
            }
            Ok(())
        }),
    )?;
    body(
        &helper,
        "record_retry_attempt",
        parse_quote!({
            validate_retry_attempt(ticket, policy)?;
            let attempt = state
                .action_attempts
                .get_mut(ticket.step.as_usize())
                .ok_or(RuntimeError::InvalidActionCompletion)?;
            let Some(next) =
                vb_core::action::retry::next_attempt(*attempt, ticket.attempt, policy.max_attempts)
            else {
                *attempt = (*attempt).max(ticket.attempt);
                return Ok(false);
            };
            *attempt = next;
            Ok(true)
        }),
    )?;
    let recovery = read(&runtime.join("runtime/recovery_product/immediate_retry.rs"))?;
    let remaining: syn::Expr = parse_quote!(input_scope::immediate_left(
        delay,
        action,
        failed_id,
        ticket.capacity,
        limit,
        advances
    ));
    body(
        &recovery,
        "remaining_immediate_retry",
        parse_quote!({
            let Some(node) = workflow.node(failed.step) else {
                return Ok(None);
            };
            let (Some(policy), Some(ticket)) = (node.retry, failed.ticket) else {
                return Ok(None);
            };
            let action = match node.kind {
                CompiledNodeKind::Do { action, .. } => Some(action.get()),
                _ => None,
            };
            let limit = policy.max_attempts;
            let advances = vb_core::action::retry::can_advance(ticket.attempt, limit);
            let delay = policy.delay_ms;
            let failed_id = failed.action.get();
            match #remaining {
                Remaining::None => Ok(None),
                Remaining::CapacityMismatch => Err(super::attempts::action_capacity_mismatch()),
                Remaining::Retry => Ok(Some(ticket)),
            }
        }),
    )
}
