mod borrowed;
mod callbacks;
mod calls;
mod controls;
mod gate_sites;
mod obligations;
mod retry_tail;
use super::super::source::{excluded, scan};
use controls::{Controls, reject_changed_retry_capture};
use obligations::{check_schedule, obligation};
use quote::ToTokens;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
#[cfg(test)]
use syn::Expr;
use syn::{ImplItem, Item, Type, visit::Visit};

pub(super) fn bind(root: &Path, routes: &mut BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let mut methods = BTreeMap::new();
    let base = root.join("crates/vb_runtime/src/shard");
    let mut helpers = borrowed::Borrowed::default();
    let mut graph = BTreeSet::new();
    let mut sources = BTreeSet::new();
    scan(&base, "mod.rs", &mut |path, items| {
        if sources.insert(path.to_path_buf()) {
            let key = path.strip_prefix(&base).map_err(|e| e.to_string())?;
            let digest = super::super::source::digest(items);
            graph.insert(format!("ShardSource\t{}\t{digest}", key.display()));
        }
        gate_sites::collect(items, &mut graph)?;
        helpers.collect(path, items, &mut methods)?;
        collect_methods(items, &mut methods)
    })?;
    retry_tail::link(&mut methods)?;
    check_schedule(&methods)?;
    reject_changed_retry_capture()?;
    callbacks::check(&methods)?;
    let mut rows = BTreeSet::new();
    let mut pending = Vec::new();
    for route in routes.iter() {
        let mut fields = route.split('\t');
        let (command, first, second) = match std::array::from_fn(|_| fields.next()) {
            [
                Some("ShardDispatch"),
                Some(command),
                Some(_),
                Some(_),
                Some(first),
                Some(second),
                None,
            ] => (command, first, second),
            [
                Some("ShardBranch"),
                Some(_),
                Some(_),
                Some(_),
                Some(_),
                Some(_),
                None,
            ] => continue,
            _ => return Err(format!("invalid shard route: {route}")),
        };
        for method in [first, second] {
            if method == "None" {
                continue;
            }
            let (model, replay) = obligation(command, method)?;
            if !include_str!("../../required.txt")
                .lines()
                .any(|line| line == replay)
            {
                return Err(format!("{model} replay not required: {replay}"));
            }
            let replay = replay
                .rsplit_once("::")
                .ok_or("unqualified handler replay")?
                .1;
            let controls = if method == "SetShuttingDown" {
                graph.insert("ShardHandlerNode\tset_shutting_down\tcontrol.shutting_down = true; return Ok(false)".into());
                "set_shutting_down"
            } else if matches!(method, "settle_delivery" | "deliver_bound_gate_decision") {
                pending.push(method.to_owned());
                "exact_body"
            } else {
                pending.push(method.to_owned());
                methods
                    .get(method)
                    .ok_or_else(|| format!("missing production handler {method}"))?
                    .controls
                    .as_str()
            };
            rows.insert(format!(
                "ShardHandler\t{command}\t{method}\t{model}\t{replay}\t{controls}"
            ));
        }
    }
    routes.extend(rows);
    let mut reachable = BTreeSet::new();
    while let Some(caller) = pending.pop() {
        if !reachable.insert(caller.clone()) {
            continue;
        }
        let method = methods
            .get(&caller)
            .ok_or_else(|| format!("missing reachable production handler {caller}"))?;
        if let Some(name) = &method.calls.opaque {
            return Err(format!(
                "opaque macro in reachable handler {caller}: {name}"
            ));
        }
        graph.insert(format!("ShardHandlerNode\t{caller}\t{}", method.digest));
        for handoff in &method.calls.handoffs {
            if caller == "commit_gate_failure" && handoff == "append_pair" {
                continue;
            }
            let callee = helpers.resolve(handoff)?;
            graph.insert(format!("ShardHandlerEdge\t{caller}\t{callee}"));
            pending.push(callee.to_owned());
        }
        for callee in &method.calls.targets {
            if !methods.contains_key(callee) {
                return Err(format!("unresolved self call {caller}::{callee}"));
            }
            graph.insert(format!("ShardHandlerEdge\t{caller}\t{callee}"));
            pending.push(callee.clone());
        }
    }
    Ok(graph)
}

fn collect_methods(items: &[Item], methods: &mut BTreeMap<String, Method>) -> Result<(), String> {
    for item in items {
        match item {
            Item::Impl(block) if excluded(&block.attrs) => continue,
            Item::Impl(block) if matches!(&*block.self_ty, Type::Path(p) if p.path.segments.last().is_some_and(|segment| segment.ident == "Shard")) =>
            {
                if block.trait_.is_some() || !block.attrs.is_empty() {
                    return Err("trait or attributed Shard impl unhandled".into());
                }
                for member in &block.items {
                    let ImplItem::Fn(method) = member else {
                        return Err("non-function Shard impl member unhandled".into());
                    };
                    if excluded(&method.attrs) {
                        continue;
                    }
                    if method.attrs.iter().any(|attr| {
                        !attr.path().is_ident("allow")
                            && !attr.path().is_ident("cold")
                            && !attr.path().is_ident("inline")
                            && !attr.path().is_ident("must_use")
                            && !attr.path().is_ident("doc")
                            && attr.meta != syn::parse_quote!(cfg(not(kani)))
                            && attr.meta != syn::parse_quote!(cfg_attr(not(test), allow(dead_code)))
                    }) {
                        return Err(format!("unhandled method attribute: {}", method.sig.ident));
                    }
                    let name = method.sig.ident.to_string();
                    if method.sig.asyncness.is_some() {
                        return Err(format!("async shard method unhandled: {name}"));
                    }
                    if methods
                        .insert(name.clone(), retry_tail::checked(method)?)
                        .is_some()
                    {
                        return Err(format!("ambiguous handler {name}"));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

struct Method {
    controls: String,
    digest: blake3::Hash,
    calls: Calls,
}

impl Method {
    fn from_fn(method: &syn::ImplItemFn) -> Self {
        let mut controls = Controls::default();
        controls.visit_block(&method.block);
        let mut calls = Calls {
            callbacks: callbacks::parameters(&method.sig),
            ..Calls::default()
        };
        calls.visit_block(&method.block);
        Self {
            controls: controls.events.join("__"),
            digest: blake3::hash(method.to_token_stream().to_string().as_bytes()),
            calls,
        }
    }
}

#[derive(Default)]
struct Calls {
    targets: BTreeSet<String>,
    opaque: Option<String>,
    borrowed: Option<String>,
    aliases: Vec<String>,
    handoffs: BTreeSet<String>,
    callbacks: Vec<callbacks::Callback>,
}

#[test]
fn graph_tracks_nested_calls_and_effect_order() {
    let left = Method::from_fn(&syn::parse_quote!(
        fn handle(&mut self) {
            if self.allowed() {
                self.commit().map_err(Self::refuse)?;
                self.publish(run);
            }
        }
    ));
    let right = Method::from_fn(&syn::parse_quote!(
        fn handle(&mut self) {
            if self.allowed() {
                self.publish(run);
                self.commit().map_err(Self::refuse)?;
            }
        }
    ));
    assert_eq!(
        left.calls.targets,
        BTreeSet::from([
            "allowed".into(),
            "commit".into(),
            "publish".into(),
            "refuse".into()
        ])
    );
    assert_eq!(left.calls.targets, right.calls.targets);
    assert_ne!(left.digest, right.digest);
}

#[test]
fn graph_distinguishes_reborrowed_handlers_from_field_calls() {
    let method = Method::from_fn(&syn::parse_quote!(
        fn handle(&mut self) {
            if (&*self).allowed() {
                (&mut *self).finish_run();
                (&mut self.journal).append();
            }
        }
    ));
    assert_eq!(
        method.calls.targets,
        BTreeSet::from(["allowed".into(), "finish_run".into()])
    );
}

#[test]
fn guard_rejects_changed_authority_and_budget_operands() {
    fn controls(expr: Expr) -> Vec<String> {
        let mut visitor = Controls::default();
        visitor.guard(&expr);
        visitor.events
    }
    assert_ne!(
        controls(syn::parse_quote!(budget_exceeded)),
        controls(syn::parse_quote!(false))
    );
    assert_ne!(
        controls(syn::parse_quote!(
            output != context.output || receipt.value() != context.value
        )),
        controls(syn::parse_quote!(
            output != output || receipt.value() != context.value
        ))
    );
    assert_ne!(
        controls(syn::parse_quote!(self.stale_run_attempt(ticket, pending))),
        controls(syn::parse_quote!(self.stale_run_attempt(pending, ticket)))
    );
    assert_ne!(
        controls(syn::parse_quote!(if self.allowed(run) {
            self.publish(state);
        })),
        controls(syn::parse_quote!(if self.allowed(run) {
            self.publish(other);
        })),
        "nested effect operand changes must be bound"
    );
    assert_ne!(
        controls(syn::parse_quote!(if self.allowed(run) {
            self.publish(state);
        })),
        controls(syn::parse_quote!(if self.allowed(run) {
            self.publish(state);
            self.audit();
        })),
        "new nested effects must be bound"
    );
}
