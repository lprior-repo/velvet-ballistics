mod borrowed;
mod callbacks;
mod gate_sites;

use super::super::source::{excluded, scan};
use quote::ToTokens;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use syn::{
    BinOp, Expr, ImplItem, Item, Type,
    visit::{self, Visit},
};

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

fn check_schedule(methods: &BTreeMap<String, Method>) -> Result<(), String> {
    for (name, effects) in [
        (
            "resume_and_drive",
            "append_resumed_event__try__drive_run__observe_resume_drive_result__try__Resumed__ResumeResult__Ok",
        ),
        ("apply_awaiting_action", "commit_awaiting_action"),
        (
            "commit_awaiting_action",
            "prepare_fenced_action_ticket__BeforeCommit__map_err__try__prepare_awaiting_action__BeforeCommit__map_err__try__commit_awaiting_action_plan",
        ),
        (
            "commit_awaiting_action_plan",
            concat!(
                "if__var_self__var_state__mut_ref__var_journal_events__ref__",
                "charge_drive_journal_bytes__var_DriveApplyFailure__var_BeforeCommit__map_err__try__not__then__",
                "fail_run_on_journal_budget__return__end__append_journal_event_batch__BeforeCommit__map_err__try__publish_awaiting_action_plan"
            ),
        ),
        (
            "publish_awaiting_action_plan",
            concat!(
                "restore__count_issue__push_trace_events__ActionScheduled__push__executed__add_executed_step_delta__",
                "publish_awaiting_action_state__AfterCommit__map_err__try__pending_action_insert__AfterCommit__map_err__try__",
                "clear_matching_action_timer__AwaitAction__apply__AfterCommit__map_err"
            ),
        ),
    ] {
        let actual = methods
            .get(name)
            .ok_or_else(|| format!("missing handler {name}"))?;
        if actual.controls != effects {
            return Err(format!(
                "unbound order of effects in {name}: {}",
                actual.controls
            ));
        }
    }
    if !include_str!("../../required.txt").lines().any(|name| name == "runtime::tests::scenarios::attempt_model::journal_before_dispatch_replays_commit_cuts") {
        return Err("missing JournalBeforeDispatch replay".into());
    }
    Ok(())
}

fn obligation(command: &str, method: &str) -> Result<(&'static str, &'static str), String> {
    if command == "IpcCancel" || method == "deliver_bound_gate_decision" {
        return Ok(("DeliverySettlement", super::settlement::REPLAY));
    }
    Ok(match command {
        "Submit"
        | "SubmitPrePersisted"
        | "SubmitTenantScoped"
        | "SubmitWithLifetimeCap"
        | "SubmitWithContracts"
        | "SubmitWithInputs"
        | "SubmitWithInputsAndContracts"
        | "SubmitTenantWithInputsAndContracts" => (
            "SubmissionCommands",
            "runtime::tests::scenarios::submission_model::submission_model_replays_tlc_commands",
        ),
        "OpenGate"
        | "OpenBoundGate"
        | "SubmitGateDecision"
        | "SubmitBoundGateDecision"
        | "EscalateGate"
        | "EscalateBoundGate" => (
            "GateLifecycle",
            "runtime::tests::scenarios::gate_lifecycle_model::gate_lifecycle_model_replays_tlc_decisions",
        ),
        "ActionCompleted" | "IpcActionCompleted" | "ActionCompletedLegacy" => (
            "ActionBoundary",
            "runtime::tests::scenarios::action_boundary_model::action_boundary_model_replays_tlc_effects",
        ),
        "RegisteredActionCompleted" => (
            "RegisteredDelivery",
            "shard::lifecycle::tests::registered_model::registered_model_replays_tlc_receipts",
        ),
        "ActionFailed" | "RuntimeActionFailed" | "IpcActionFailed" => (
            "RetryFSM",
            "runtime::tests::scenarios::retry_failure_model::retry_failure_model_replays_tlc_decisions",
        ),
        "AskAnswered" | "IpcAskAnswered" => (
            "AskCommit",
            "shard::lifecycle::tests::handle_ask_answer_batch_append_failures_leave_no_partial_rows",
        ),
        "ActivateOwnedSubmission" => (
            "OwnedActivation",
            "runtime::tests::scenarios::owned_activation_model::owned_activation_replays_tlc_prefixes",
        ),
        "Recover" => (
            "RecoverCommand",
            "shard::lifecycle::tests::recover_command_model::recover_command_replays_tlc_outcomes",
        ),
        "Resume" => (
            "ResumeBoundary",
            "shard::lifecycle::tests::resume_model::resume_model_replays_tlc_journal_outcomes",
        ),
        "TimerFired" => (
            "WaitRecovery",
            "runtime::tests::scenarios::repeated_timer_dst::repeated_timer_dst_replays_every_tlc_edge",
        ),
        "Cancel" | "Kill" => (
            "TerminalCommands",
            "shard::lifecycle::tests::terminal_model::terminal_model_replays_tlc_stop_outcomes",
        ),
        "Inspect" | "Shutdown" => (
            "ShardScheduler",
            "runtime::scheduler_model::scheduler_model_replays_tlc_queues",
        ),
        _ => return Err(format!("unbound command: {command}")),
    })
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
                        .insert(name.clone(), Method::from_fn(method))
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

impl Calls {
    fn shard(&self, mut expr: &Expr) -> bool {
        loop {
            expr = match expr {
                Expr::Paren(e) => &e.expr,
                Expr::Group(e) => &e.expr,
                Expr::Reference(e) => &e.expr,
                Expr::Unary(e) if matches!(e.op, syn::UnOp::Deref(_)) => &e.expr,
                Expr::Path(p) => {
                    return p.path.is_ident(self.borrowed.as_deref().unwrap_or("self"))
                        || self.aliases.iter().any(|s| p.path.is_ident(s.as_str()));
                }
                _ => return false,
            };
        }
    }

    fn handoff(&mut self, name: &str, args: &syn::punctuated::Punctuated<Expr, syn::Token![,]>) {
        for (i, arg) in args.iter().enumerate() {
            if self.shard(arg) {
                if i == 0 {
                    self.handoffs.insert(name.to_owned());
                } else {
                    self.opaque = Some(format!("shard argument {i} to {name}"));
                }
            }
        }
    }
}

impl<'ast> Visit<'ast> for Calls {
    fn visit_block(&mut self, block: &'ast syn::Block) {
        let scope = (self.aliases.len(), self.callbacks.len());
        visit::visit_block(self, block);
        self.aliases.truncate(scope.0);
        self.callbacks.truncate(scope.1);
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        visit::visit_local(self, local);
        self.local_closure(local);
        if let Some(init) = &local.init
            && self.shard(&init.expr)
        {
            match &local.pat {
                syn::Pat::Ident(i) => self.aliases.push(i.ident.to_string()),
                _ => self.opaque = Some("complex shard alias".into()),
            }
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Expr::Path(p) = &*call.func {
            let mut parts = p.path.segments.iter().rev();
            if let Some(f) = parts.next() {
                match parts.next() {
                    Some(owner)
                        if owner.ident == "Shard"
                            || (self.borrowed.is_none() && owner.ident == "Self") => {}
                    Some(owner) => {
                        self.handoff(&format!("{}__{}", owner.ident, f.ident), &call.args)
                    }
                    None if self.calls_back(&f.ident.to_string()) => {}
                    None => self.handoff(&f.ident.to_string(), &call.args),
                }
            }
        } else if call.args.iter().any(|a| self.shard(a)) {
            self.opaque = Some("indirect shard call".into());
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        let scope = self.aliases.len();
        self.closure_aliases(closure);
        visit::visit_expr_closure(self, closure);
        self.aliases.truncate(scope);
    }

    fn visit_expr_if(&mut self, branch: &'ast syn::ExprIf) {
        if !excluded(&branch.attrs) {
            visit::visit_expr_if(self, branch);
        }
    }
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let scope = self.aliases.len();
        if self.shard(&call.receiver) {
            self.targets.insert(call.method.to_string());
            if callbacks::takes(&call.method.to_string()) {
                self.callback_argument(call.args.last());
            }
        }
        self.handoff(&call.method.to_string(), &call.args);
        visit::visit_expr_method_call(self, call);
        self.aliases.truncate(scope);
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        let mut segments = path.path.segments.iter().rev();
        if let (Some(method), Some(owner)) = (segments.next(), segments.next())
            && ((self.borrowed.is_none() && owner.ident == "Self") || owner.ident == "Shard")
        {
            self.targets.insert(method.ident.to_string());
        }
        visit::visit_expr_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let name = mac.path.to_token_stream().to_string();
        if name == "matches" {
            let parse = |input: syn::parse::ParseStream<'_>| -> syn::Result<_> {
                let value = input.parse::<Expr>()?;
                input.parse::<syn::Token![,]>()?;
                syn::Pat::parse_multi_with_leading_vert(input)?;
                let guard = if input.peek(syn::Token![if]) {
                    input.parse::<syn::Token![if]>()?;
                    Some(input.parse::<Expr>()?)
                } else {
                    None
                };
                input.parse::<Option<syn::Token![,]>>()?;
                Ok((value, guard))
            };
            if let Ok((value, guard)) = mac.parse_body_with(parse) {
                self.visit_expr(&value);
                if let Some(guard) = guard {
                    self.visit_expr(&guard);
                }
                return;
            }
            self.opaque = Some(name);
            return;
        }
        if !matches!(
            name.as_str(),
            "format" | "vec" | "debug_assert" | "debug_assert_eq"
        ) || mac
            .tokens
            .to_string()
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|s| {
                matches!(s, "self" | "Self" | "Shard")
                    || self.borrowed.as_deref() == Some(s)
                    || self.aliases.iter().any(|a| a == s)
            })
        {
            self.opaque = Some(name);
        }
    }
}

#[derive(Default)]
struct Controls {
    events: Vec<String>,
    in_guard: bool,
}

/// The words of a match pattern, so that two arms cannot change places unseen.
fn arm_name(pattern: &syn::Pat) -> String {
    pattern
        .to_token_stream()
        .to_string()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn reject_changed_retry_capture() -> Result<(), String> {
    let changed: syn::Block = syn::parse_quote!({
        let withheld = self
            .control
            .retry_withheld
            .get_full(&run)
            .map(|(at, _, reason)| (0, *reason));
    });
    let mut controls = Controls::default();
    controls.visit_block(&changed);
    if controls
        .events
        .iter()
        .any(|event| event == "capture_retry_position_and_reason")
    {
        return Err("changed terminal retry position escaped detection".into());
    }
    Ok(())
}

impl Controls {
    fn mark(&mut self, name: &str) {
        self.events.push(name.into());
    }

    fn guard(&mut self, expr: &Expr) {
        let outer = std::mem::replace(&mut self.in_guard, true);
        self.visit_expr(expr);
        self.in_guard = outer;
    }
}

impl<'ast> Visit<'ast> for Controls {
    fn visit_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::If(e) => {
                self.mark("if");
                self.guard(&e.cond);
                self.mark("then");
                self.visit_block(&e.then_branch);
                if let Some((_, other)) = &e.else_branch {
                    self.mark("else");
                    self.visit_expr(other);
                }
                self.mark("end");
            }
            Expr::Match(e) => {
                self.mark("match");
                self.guard(&e.expr);
                for arm in &e.arms {
                    self.events
                        .push(if arm.pat == syn::parse_quote!(Some(pending)) {
                            "some_pending".into()
                        } else if arm.pat == syn::parse_quote!(Some(_) | None) {
                            "other_or_missing".into()
                        } else {
                            format!("arm_{}", arm_name(&arm.pat))
                        });
                    if let Some((_, guard)) = &arm.guard {
                        self.guard(guard);
                        self.mark("then");
                    }
                    self.visit_expr(&arm.body);
                }
                self.mark("end");
            }
            Expr::Binary(e) => {
                self.visit_expr(&e.left);
                self.mark(match e.op {
                    BinOp::Or(_) => "or",
                    BinOp::And(_) => "and",
                    BinOp::Eq(_) => "eq",
                    BinOp::Ne(_) => "ne",
                    _ => "unsupported",
                });
                self.visit_expr(&e.right);
            }
            Expr::Assign(e) => {
                self.visit_expr(&e.right);
                match &*e.left {
                    Expr::Field(f) => match &f.member {
                        syn::Member::Named(n) => self.events.push(format!("set_{n}")),
                        _ => self.mark("unsupported"),
                    },
                    _ => self.mark("unsupported"),
                }
            }
            _ => {
                visit::visit_expr(self, expr);
                match expr {
                    Expr::Call(e) => match &*e.func {
                        Expr::Path(p) => self.events.push(
                            p.path
                                .segments
                                .last()
                                .map_or_else(|| "unsupported".into(), |s| s.ident.to_string()),
                        ),
                        _ => self.mark("unsupported"),
                    },
                    Expr::MethodCall(e) => self.events.push(e.method.to_string()),
                    Expr::Try(_) => self.mark("try"),
                    Expr::Return(_) => self.mark("return"),
                    Expr::Unary(e) if matches!(e.op, syn::UnOp::Not(_)) => self.mark("not"),
                    Expr::Path(p) if self.in_guard => {
                        if p.qself.is_some()
                            || p.path.leading_colon.is_some()
                            || p.path.segments.iter().any(|s| !s.arguments.is_empty())
                        {
                            self.mark("unsupported");
                        } else {
                            for segment in &p.path.segments {
                                self.events.push(format!("var_{}", segment.ident));
                            }
                        }
                    }
                    Expr::Field(f) if self.in_guard => match &f.member {
                        syn::Member::Named(name) => self.events.push(format!("field_{name}")),
                        _ => self.mark("unsupported"),
                    },
                    Expr::Let(e) if self.in_guard => {
                        self.mark(if *e.pat == syn::parse_quote!(Some(gate)) {
                            "some_gate"
                        } else {
                            "unsupported"
                        })
                    }
                    Expr::Reference(r) if self.in_guard => self.mark(if r.mutability.is_some() {
                        "mut_ref"
                    } else {
                        "ref"
                    }),
                    Expr::Array(_) if self.in_guard => self.mark("array"),
                    Expr::Lit(_)
                    | Expr::Tuple(_)
                    | Expr::Block(_)
                    | Expr::Closure(_)
                    | Expr::Struct(_)
                        if self.in_guard =>
                    {
                        self.mark("unsupported")
                    }
                    Expr::Path(p) if p.path.segments.len() > 1 => {
                        if let Some(s) = p.path.segments.last() {
                            self.events.push(s.ident.to_string());
                        }
                    }
                    Expr::Struct(e) => {
                        if let Some(s) = e.path.segments.last() {
                            self.events.push(s.ident.to_string());
                        }
                    }
                    Expr::Array(_)
                    | Expr::Block(_)
                    | Expr::Closure(_)
                    | Expr::Field(_)
                    | Expr::Let(_)
                    | Expr::Lit(_)
                    | Expr::Macro(_)
                    | Expr::Paren(_)
                    | Expr::Path(_)
                    | Expr::Reference(_)
                    | Expr::Tuple(_) => {}
                    _ => self.mark("unsupported"),
                }
            }
        }
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        if let syn::Pat::Ident(pat) = &local.pat
            && pat.ident == "withheld"
        {
            let expected: syn::Stmt = syn::parse_quote! {
                let withheld = self.control.retry_withheld.get_full(&run)
                    .map(|(at, _, reason)| (at, *reason));
            };
            if matches!(&expected, syn::Stmt::Local(binding) if binding == local) {
                self.mark("capture_retry_position_and_reason");
                return;
            }
        }
        if let syn::Pat::Ident(pat) = &local.pat
            && pat.ident == "budget_exceeded"
        {
            let expected: syn::Stmt = syn::parse_quote! {
                let budget_exceeded = self.append_retryable_action_failure(run, &preflight, retry_timer.as_ref())?;
            };
            if !matches!(&expected, syn::Stmt::Local(binding) if binding == local) {
                self.mark("unsupported");
            }
        }
        visit::visit_local(self, local);
    }

    fn visit_expr_call(&mut self, e: &'ast syn::ExprCall) {
        for arg in &e.args {
            self.visit_expr(arg);
        }
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        if *m == syn::parse_quote!(matches!(decision, GateDecision::Deny)) {
            self.mark("decision_Deny");
        } else if *m == syn::parse_quote!(matches!(input.decision, GateDecision::Deny)) {
            self.mark("input_decision_Deny");
        } else {
            self.mark("unsupported");
        }
    }

    fn visit_stmt_macro(&mut self, _: &'ast syn::StmtMacro) {
        self.mark("unsupported");
    }
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {
        self.mark("unsupported");
    }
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
