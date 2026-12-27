//! Commands whose sender was already told "accepted". The model is
//! specs/tla/DeliverySettlement.tla; `settle` itself is proved in Verus.
use std::collections::BTreeMap;
use syn::{Block, Expr, ImplItem, Item, Stmt, parse_quote};

pub(super) const REPLAY: &str =
    "shard::lifecycle::tests::delivery_model::delivery_model_replays_tlc_settlements";

pub(super) fn check(delivery: &syn::File, gates: &syn::File) -> Result<(), String> {
    bound(delivery, "settle_delivery", &settle())?;
    bound(gates, "deliver_bound_gate_decision", &deliver_gate())?;
    reject_planted_bugs(delivery, gates)
}

/// The body of the `IpcCancel` arm, exactly.
pub(super) fn is_cancel(body: &Expr) -> bool {
    *body
        == parse_quote!({
            let over = !self.run_state_contains(run) && self.terminal_runs_contains(run);
            self.settle_delivery(run, |shard| shard.handle_cancel(run, None))?;
            if over {
                let reason = String::from("the run was already over");
                self.trace_ring.record_dropped_command(run, reason);
            }
        })
}

fn settle() -> Block {
    parse_quote!({
        use crate::shard::delivery::{Settlement, settle};
        let before = self.journal_sequence_for(run).get();
        let result = apply(self);
        let after = self.journal_sequence_for(run).get();
        let refusal = result
            .as_ref()
            .is_err_and(RuntimeError::is_delivery_refusal);
        let ended = self.terminal_runs_contains(run);
        match settle(result.is_err(), refusal, before, after, ended) {
            Settlement::Applied | Settlement::RunEnded => Ok(()),
            Settlement::Refused => {
                if let Err(refusal) = result {
                    self.trace_ring
                        .record_dropped_command(run, refusal.to_string());
                }
                Ok(())
            }
            Settlement::Stop => result,
        }
    })
}

fn deliver_gate() -> Block {
    parse_quote!({
        let decide = |shard: &mut Self| {
            shard
                .submit_bound_gate_decision(run, input, operator_trust)
                .map(|_record| ())
        };
        match operator_trust {
            vb_core::manual_gate::OperatorTrust::LocalSocketClaim => {
                self.settle_delivery(run, decide)
            }
            vb_core::manual_gate::OperatorTrust::InProcessCaller => decide(self),
        }
    })
}

fn methods(file: &mut syn::File) -> impl Iterator<Item = &mut syn::ImplItemFn> {
    file.items
        .iter_mut()
        .filter_map(|item| match item {
            Item::Impl(block) => Some(&mut block.items),
            _ => None,
        })
        .flatten()
        .filter_map(|member| match member {
            ImplItem::Fn(method) => Some(method),
            _ => None,
        })
}

fn bound(file: &syn::File, name: &str, body: &Block) -> Result<(), String> {
    let mut file = file.clone();
    let mut found = methods(&mut file).filter(|method| method.sig.ident == name);
    match (found.next(), found.next()) {
        (Some(method), None) if method.attrs.is_empty() && method.block == *body => Ok(()),
        _ => Err(format!("unbound delivery settlement in {name}")),
    }
}

fn reject_planted_bugs(delivery: &syn::File, gates: &syn::File) -> Result<(), String> {
    let refused =
        |label: &str, name: &str, file: &syn::File, body: &Block| match bound(file, name, body) {
            Err(_) => Ok(()),
            Ok(()) => Err(format!("planted delivery bug escaped: {label}")),
        };
    let mut measured_late = delivery.clone();
    let mut dropped_stop = delivery.clone();
    let mut unsettled = gates.clone();
    let mut changed = BTreeMap::from([
        ("settle_delivery", 0_u8),
        ("deliver_bound_gate_decision", 0),
    ]);
    for method in methods(&mut measured_late).filter(|m| m.sig.ident == "settle_delivery") {
        method.block.stmts.swap(1, 2);
    }
    for method in methods(&mut dropped_stop).filter(|m| m.sig.ident == "settle_delivery") {
        if let Some(Stmt::Expr(Expr::Match(outcome), None)) = method.block.stmts.last_mut()
            && let Some(stop) = outcome.arms.last_mut()
        {
            *stop.body = parse_quote!(Ok(()));
            changed.insert("settle_delivery", 1);
        }
    }
    for method in methods(&mut unsettled).filter(|m| m.sig.ident == "deliver_bound_gate_decision") {
        if let Some(Stmt::Expr(Expr::Match(trust), None)) = method.block.stmts.last_mut()
            && let [socket, caller] = trust.arms.as_mut_slice()
        {
            socket.body = caller.body.clone();
            changed.insert("deliver_bound_gate_decision", 1);
        }
    }
    if changed.values().any(|count| *count == 0) {
        return Err("planted delivery bugs no longer apply".into());
    }
    refused(
        "sequence read after the command",
        "settle_delivery",
        &measured_late,
        &settle(),
    )?;
    refused(
        "failed command reported as applied",
        "settle_delivery",
        &dropped_stop,
        &settle(),
    )?;
    refused(
        "socket decision not settled",
        "deliver_bound_gate_decision",
        &unsettled,
        &deliver_gate(),
    )?;
    let twice: Expr = parse_quote!({
        let over = !self.run_state_contains(run) && self.terminal_runs_contains(run);
        self.handle_cancel(run, None)?;
        self.settle_delivery(run, |shard| shard.handle_cancel(run, None))?;
        if over {
            let reason = String::from("the run was already over");
            self.trace_ring.record_dropped_command(run, reason);
        }
    });
    if is_cancel(&twice) {
        return Err("planted delivery bug escaped: cancel outside the settlement".into());
    }
    Ok(())
}
