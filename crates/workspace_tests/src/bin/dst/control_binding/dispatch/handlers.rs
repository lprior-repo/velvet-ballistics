use super::super::parse_source;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use syn::{
    BinOp, Expr, ImplItem, Item, Type,
    visit::{self, Visit},
};

pub(super) fn bind(root: &Path, routes: &BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let mut methods = BTreeMap::new();
    let base = root.join("crates/vb_runtime/src/shard");
    scan(&base, "lifecycle.rs", &mut methods)?;
    check_schedule(&methods)?;
    let publish = methods
        .get_mut("publish_awaiting_action_plan")
        .ok_or("missing schedule publication")?;
    *publish = publish.replacen(
        "restore__push_trace_events",
        "push_trace_events__restore",
        1,
    );
    if check_schedule(&methods).is_ok() {
        return Err("reordered schedule effects escaped detection".into());
    }
    methods.remove("publish_awaiting_action_plan");
    if check_schedule(&methods).is_ok() {
        return Err("unbound schedule publication escaped detection".into());
    }
    let mut rows = BTreeSet::new();
    for route in routes {
        let fields = route.split('\t').collect::<Vec<_>>();
        let ["ShardDispatch", command, _, _, first, second] = fields.as_slice() else {
            continue;
        };
        let (model, replay) = obligation(command)?;
        if !include_str!("../../required.txt")
            .lines()
            .any(|line| line.rsplit("::").next() == Some(replay))
        {
            return Err(format!("{model} replay not required: {replay}"));
        }
        for method in [*first, *second] {
            let controls = match method {
                "None" => continue,
                "SetShuttingDown" => "set_shutting_down",
                _ => methods
                    .get(method)
                    .ok_or_else(|| format!("missing production handler {method}"))?,
            };
            rows.insert(format!(
                "ShardHandler\t{command}\t{method}\t{model}\t{replay}\t{controls}"
            ));
        }
    }
    Ok(rows)
}

fn check_schedule(methods: &BTreeMap<String, String>) -> Result<(), String> {
    for (name, effects) in [
        ("apply_awaiting_action", "commit_awaiting_action"),
        (
            "commit_journaled_action",
            "prepare_awaiting_action__BeforeCommit__map_err__try__commit_awaiting_action_plan",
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
                "restore__push_trace_events__ActionScheduled__push__executed__add_executed_step_delta__",
                "publish_awaiting_action_state__AfterCommit__map_err__try__pending_action_insert__AfterCommit__map_err__try__",
                "clear_matching_action_timer__AwaitAction__apply__AfterCommit__map_err"
            ),
        ),
    ] {
        let actual = methods
            .get(name)
            .ok_or_else(|| format!("missing JournalBeforeDispatch::{name}"))?;
        if actual != effects {
            return Err(format!("unbound JournalBeforeDispatch::{name}: {actual}"));
        }
    }
    if !include_str!("../../required.txt").lines().any(|name| name == "runtime::tests::scenarios::attempt_model::journal_before_dispatch_replays_commit_cuts") {
        return Err("missing JournalBeforeDispatch replay".into());
    }
    Ok(())
}

fn obligation(command: &str) -> Result<(&'static str, &'static str), String> {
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
            "submission_model_replays_tlc_commands",
        ),
        "OpenGate"
        | "OpenBoundGate"
        | "SubmitGateDecision"
        | "SubmitBoundGateDecision"
        | "EscalateGate"
        | "EscalateBoundGate" => (
            "GateLifecycle",
            "gate_lifecycle_model_replays_tlc_decisions",
        ),
        "ActionCompleted" | "IpcActionCompleted" | "ActionCompletedLegacy" => (
            "ActionBoundary",
            "action_boundary_model_replays_tlc_effects",
        ),
        "RegisteredActionCompleted" => (
            "RegisteredDelivery",
            "registered_model_replays_tlc_receipts",
        ),
        "ActionFailed" | "RuntimeActionFailed" | "IpcActionFailed" => {
            ("RetryFSM", "retry_failure_model_replays_tlc_decisions")
        }
        "AskAnswered" | "IpcAskAnswered" => (
            "AskQueueAuthority",
            "handle_ask_answer_batch_append_failures_leave_no_partial_rows",
        ),
        "ActivateOwnedSubmission" => ("OwnedActivation", "owned_activation_replays_tlc_prefixes"),
        "Recover" => ("RecoverCommand", "recover_command_replays_tlc_outcomes"),
        "Resume" => (
            "ResumeBoundary",
            "resume_model_replays_tlc_journal_outcomes",
        ),
        "TimerFired" => ("WaitRecovery", "repeated_timer_dst_replays_every_tlc_edge"),
        "Cancel" | "Kill" => (
            "TerminalCommands",
            "terminal_model_replays_tlc_stop_outcomes",
        ),
        "Inspect" | "Shutdown" => ("ShardScheduler", "scheduler_model_replays_tlc_queues"),
        _ => return Err(format!("unbound command: {command}")),
    })
}

fn scan(base: &Path, name: &str, methods: &mut BTreeMap<String, String>) -> Result<(), String> {
    let file = parse_source(base, name)?;
    let parent = base.join(name);
    collect(
        parent.parent().ok_or("missing source directory")?,
        &file.items,
        methods,
    )
}

fn collect(
    base: &Path,
    items: &[Item],
    methods: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for item in items {
        match item {
            Item::Macro(m) if m.mac.path.is_ident("include") && m.attrs.is_empty() => {
                let name = m
                    .mac
                    .parse_body::<syn::LitStr>()
                    .map_err(|e| e.to_string())?;
                scan(base, &name.value(), methods)?;
            }
            Item::Mod(m) if m.attrs.iter().all(|a| a.path().is_ident("path")) => {
                if let Some((_, items)) = &m.content {
                    collect(base, items, methods)?;
                } else if let [a] = m.attrs.as_slice() {
                    let syn::Meta::NameValue(n) = &a.meta else {
                        return Err("invalid module path".into());
                    };
                    let Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(name),
                        ..
                    }) = &n.value
                    else {
                        return Err("nonliteral module path".into());
                    };
                    scan(base, &name.value(), methods)?;
                }
            }
            Item::Impl(block)
                if block.trait_.is_none()
                    && block.attrs.is_empty()
                    && matches!(&*block.self_ty, Type::Path(p) if p.path.is_ident("Shard")) =>
            {
                for member in &block.items {
                    let ImplItem::Fn(method) = member else {
                        continue;
                    };
                    if method.attrs.iter().any(|a| {
                        !a.path().is_ident("allow")
                            && !a.path().is_ident("cold")
                            && !a.path().is_ident("inline")
                    }) {
                        continue;
                    }
                    let name = method.sig.ident.to_string();
                    let mut walk = Controls::default();
                    walk.visit_block(&method.block);
                    if methods.insert(name.clone(), walk.0.join("__")).is_some() {
                        return Err(format!("ambiguous handler {name}"));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[derive(Default)]
struct Controls(Vec<String>, bool);

impl Controls {
    fn mark(&mut self, name: &str) {
        self.0.push(name.into());
    }

    fn guard(&mut self, expr: &Expr) {
        let outer = std::mem::replace(&mut self.1, true);
        self.visit_expr(expr);
        self.1 = outer;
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
                    self.mark(if arm.pat == syn::parse_quote!(Some(pending)) {
                        "some_pending"
                    } else if arm.pat == syn::parse_quote!(Some(_) | None) {
                        "other_or_missing"
                    } else {
                        "unsupported"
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
                        syn::Member::Named(n) => self.0.push(format!("set_{n}")),
                        _ => self.mark("unsupported"),
                    },
                    _ => self.mark("unsupported"),
                }
            }
            _ => {
                visit::visit_expr(self, expr);
                match expr {
                    Expr::Call(e) => match &*e.func {
                        Expr::Path(p) => self.0.push(
                            p.path
                                .segments
                                .last()
                                .map_or_else(|| "unsupported".into(), |s| s.ident.to_string()),
                        ),
                        _ => self.mark("unsupported"),
                    },
                    Expr::MethodCall(e) => self.0.push(e.method.to_string()),
                    Expr::Try(_) => self.mark("try"),
                    Expr::Return(_) => self.mark("return"),
                    Expr::Unary(e) if matches!(e.op, syn::UnOp::Not(_)) => self.mark("not"),
                    Expr::Path(p) if self.1 => {
                        if p.qself.is_some()
                            || p.path.leading_colon.is_some()
                            || p.path.segments.iter().any(|s| !s.arguments.is_empty())
                        {
                            self.mark("unsupported");
                        } else {
                            for segment in &p.path.segments {
                                self.0.push(format!("var_{}", segment.ident));
                            }
                        }
                    }
                    Expr::Field(f) if self.1 => match &f.member {
                        syn::Member::Named(name) => self.0.push(format!("field_{name}")),
                        _ => self.mark("unsupported"),
                    },
                    Expr::Let(e) if self.1 => {
                        self.mark(if *e.pat == syn::parse_quote!(Some(gate)) {
                            "some_gate"
                        } else {
                            "unsupported"
                        })
                    }
                    Expr::Reference(r) if self.1 => self.mark(if r.mutability.is_some() {
                        "mut_ref"
                    } else {
                        "ref"
                    }),
                    Expr::Array(_) if self.1 => self.mark("array"),
                    Expr::Lit(_)
                    | Expr::Tuple(_)
                    | Expr::Block(_)
                    | Expr::Closure(_)
                    | Expr::Struct(_)
                        if self.1 =>
                    {
                        self.mark("unsupported")
                    }
                    Expr::Path(p) if p.path.segments.len() > 1 => {
                        if let Some(s) = p.path.segments.last() {
                            self.0.push(s.ident.to_string());
                        }
                    }
                    Expr::Struct(e) => {
                        if let Some(s) = e.path.segments.last() {
                            self.0.push(s.ident.to_string());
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
            && pat.ident == "budget_exceeded"
        {
            let expected: syn::Stmt = syn::parse_quote! {
                let budget_exceeded = self.append_action_failure_events(run, &preflight, retry_timer.as_ref())?;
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
fn guard_rejects_changed_authority_and_budget_operands() {
    fn controls(expr: Expr) -> Vec<String> {
        let mut visitor = Controls::default();
        visitor.guard(&expr);
        visitor.0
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
}
