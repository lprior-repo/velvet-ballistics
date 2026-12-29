//! One shard tick, bound statement by statement. The model is specs/tla/TickTurns.tla.
use std::collections::BTreeMap;
use syn::{Block, ImplItem, Item, parse_quote};

const REPLAY: &str =
    "runtime::tests::scenarios::tick_turns::tick_turns_replay_every_tlc_tick_on_a_real_shard";

pub(super) fn check(source: &syn::File) -> Result<(), String> {
    if !include_str!("../../required.txt")
        .lines()
        .any(|line| line == REPLAY)
    {
        return Err(format!("TickTurns replay not required: {REPLAY}"));
    }
    if !source.items.contains(&parse_quote!(
        use crate::shard::turn::{PATIENCE, Waiting, WorkClass, next_class, passed_after};
    )) {
        return Err("the tick does not use the proved turn decision".into());
    }
    bound(source)?;
    reject_planted_bugs(source)
}

fn expected() -> [(&'static str, Block); 6] {
    [
        (
            "tick",
            parse_quote!({
                self.control.completion_capture.reset();
                self.tick_inner()
            }),
        ),
        ("tick_inner", choose()),
        (
            "due_timer",
            parse_quote!({
                self.run_aggregate
                    .pending_timer_due_peek(crate::shard::helpers::timer::monotonic_now())
            }),
        ),
        (
            "serve_due_timer",
            parse_quote!({
                let Some(timer) = self.due_timer() else {
                    return Ok(());
                };
                if self.end_run_without_history(timer.run)? {
                    return Ok(());
                }
                self.handle_timer(timer.run, timer.generation, timer.deadline, timer.kind)
            }),
        ),
        ("serve_command", consume()),
        (
            "runtime_action_failure_error",
            parse_quote!({
                match error {
                    RuntimeError::RunNotFound => RuntimeError::InvalidActionCompletion,
                    other => other,
                }
            }),
        ),
    ]
}

fn choose() -> Block {
    parse_quote!({
        self.command_queue.require_unfenced()?;
        if self.control.shutting_down {
            return Ok(false);
        }
        self.expire_overdue_run_lifetime()?;
        let due = self.due_timer();
        let waiting = Waiting {
            command: !self.command_queue.is_empty(),
            timer: due.is_some(),
            run: self.next_pending_run().is_some(),
        };
        let class = next_class(self.control.passed, waiting, PATIENCE);
        self.control.passed = passed_after(self.control.passed, waiting, class);
        match class {
            Some(WorkClass::Command) => self.serve_command(),
            Some(WorkClass::Timer) => self.serve_due_timer().map(|()| true),
            Some(WorkClass::Run) => self.drive_one_pending_run().map(|()| true),
            None => Ok(true),
        }
    })
}

fn consume() -> Block {
    parse_quote!({
        let Some(queued) = self.command_queue.pop_queued() else {
            return Ok(true);
        };
        let pending_run = queued.command.run_id();
        self.ledger.pending_quota_reservation = queued
            .quota
            .zip(pending_run)
            .map(|(reservation, run)| (run, reservation));
        let cmd = queued.command;
        let submit_run = submission_run(&cmd);
        if let Some((run, ticket)) = pending_run.zip(queued.ticket) {
            self.trace_ring.begin_delivery(run, ticket);
        }
        let result = self
            .make_history_room_for(&cmd)
            .and_then(|()| self.dispatch_command(cmd));
        if queued.ticket.is_some() {
            self.trace_ring.finish_delivery(result.is_ok());
        }
        self.finish_queued_quota(submit_run, result)
    })
}

fn bound(source: &syn::File) -> Result<(), String> {
    let mut expected = BTreeMap::from(expected());
    for item in &source.items {
        let Item::Impl(block) = item else { continue };
        if block.trait_.is_some()
            || !block.attrs.is_empty()
            || *block.self_ty != parse_quote!(Shard)
        {
            continue;
        }
        for member in &block.items {
            let ImplItem::Fn(method) = member else {
                continue;
            };
            let name = method.sig.ident.to_string();
            if let Some(body) = expected.remove(name.as_str())
                && (method.attrs.iter().any(|attr| !attr.path().is_ident("doc"))
                    || method.block != body)
            {
                return Err(format!("unbound queue transition in {name}"));
            }
        }
    }
    match expected.keys().next() {
        None => Ok(()),
        Some(name) => Err(format!("missing queue dispatch boundary {name}")),
    }
}

/// Every planted change of the shipped file must be refused by name.
fn reject_planted_bugs(source: &syn::File) -> Result<(), String> {
    type Edit = fn(&mut Vec<syn::Stmt>);
    let edits: [(&str, &str, Edit); 10] = [
        ("run lifetime not expired", "tick_inner", |body| {
            body.remove(2);
        }),
        ("shutdown checked after the timers", "tick_inner", |body| {
            body.swap(1, 2);
        }),
        ("no memory of who gave way", "tick_inner", |body| {
            body.remove(6);
        }),
        ("timer and run arms exchanged", "tick_inner", |body| {
            if let Some(syn::Stmt::Expr(syn::Expr::Match(class), None)) = body.last_mut()
                && let [_, timer, run, _] = class.arms.as_mut_slice()
            {
                std::mem::swap(&mut timer.body, &mut run.body);
            }
        }),
        ("command arm skipped", "tick_inner", |body| {
            if let Some(syn::Stmt::Expr(syn::Expr::Match(class), None)) = body.last_mut()
                && let Some(command) = class.arms.first_mut()
            {
                *command.body = parse_quote!(Ok(true));
            }
        }),
        ("due timer dropped", "serve_due_timer", |body| {
            body.truncate(1);
            body.push(parse_quote!(return Ok(());));
        }),
        (
            "timer served without room for its rows",
            "serve_due_timer",
            |body| {
                body.remove(1);
            },
        ),
        ("ticket not associated", "serve_command", |body| {
            body.remove(5);
        }),
        ("delivery not settled", "serve_command", |body| {
            body.remove(7);
        }),
        ("quota left open", "serve_command", |body| {
            body.pop();
        }),
    ];
    for (label, function, edit) in edits {
        let mut planted = source.clone();
        let method = planted
            .items
            .iter_mut()
            .filter_map(|item| match item {
                Item::Impl(block) => Some(&mut block.items),
                _ => None,
            })
            .flatten()
            .find_map(|member| match member {
                ImplItem::Fn(method) if method.sig.ident == function => Some(method),
                _ => None,
            })
            .ok_or_else(|| format!("no {function} to change"))?;
        edit(&mut method.block.stmts);
        if bound(&planted) != Err(format!("unbound queue transition in {function}")) {
            return Err(format!("planted tick bug escaped: {label}"));
        }
    }
    Ok(())
}
