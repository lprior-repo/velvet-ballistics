use super::{parse_source, require_include};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use syn::{Expr, ImplItem, Item, Pat, Stmt, Type};

mod handlers;
mod payload;
mod settlement;
mod turn;

type Cases = BTreeMap<String, Vec<String>>;
type Tree = BTreeMap<String, Cases>;

pub(super) fn graph(root: &Path, commands: &[String]) -> Result<BTreeSet<String>, String> {
    let module = parse_source(root, "crates/vb_runtime/src/shard/impl_.rs")?;
    let mut tree = Tree::new();
    let mut payloads = payload::Bindings::new(root, &module)?;
    for name in [
        "dispatch",
        "dispatch_submit",
        "dispatch_gates",
        "dispatch_control",
        "dispatch_delivery",
    ] {
        let relative = format!("impl_parts/chunk_001/{name}.rs");
        require_include(&module, &relative)?;
        let file = parse_source(root, &format!("crates/vb_runtime/src/shard/{relative}"))?;
        for item in &file.items {
            let Item::Impl(block) = item else { continue };
            if block.trait_.is_some()
                || !block.attrs.is_empty()
                || !matches!(&*block.self_ty, Type::Path(p) if p.path.is_ident("Shard"))
            {
                return Err(format!("unexpected dispatch implementation in {relative}"));
            }
            for item in &block.items {
                let ImplItem::Fn(method) = item else { continue };
                let name = method.sig.ident.to_string();
                if !name.starts_with("dispatch_") {
                    continue;
                }
                let cases = cases(method, &name)?;
                payloads.record(method)?;
                if tree.insert(name.clone(), cases).is_some() {
                    return Err(format!("duplicate Shard::{name}"));
                }
            }
        }
    }
    let chunk = "crates/vb_runtime/src/shard/impl_parts/chunk_001";
    settlement::check(
        &parse_source(root, &format!("{chunk}/dispatch_delivery.rs"))?,
        &parse_source(root, &format!("{chunk}/dispatch_gates.rs"))?,
    )?;
    let path = root.join("crates/vb_runtime/tests/fixtures/shard_dispatch.tsv");
    let fixture = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut routes = routes(tree, commands)?;
    if payloads.rows.len() != commands.len() {
        return Err("missing command payload binding".into());
    }
    let graph = handlers::bind(root, &mut routes)?;
    routes.extend(payloads.rows);
    compare(&fixture, &routes)?;
    let (_, rest) = fixture.split_once('\n').ok_or("empty dispatch inventory")?;
    reject_wrong_branches()?;
    let reversed = fixture.replacen(
        "require_pending_action_ownership\thandle_action_completion",
        "handle_action_completion\trequire_pending_action_ownership",
        1,
    );
    let remapped = fixture.replacen("MapMissingRun", "Propagate", 1);
    let misrouted = fixture.replacen(
        "run__generation__deadline__kind",
        "run__deadline__generation__kind",
        1,
    );
    let premature = fixture.replacen(
        "take_run_state__try__drive_resolved_timer",
        "drive_resolved_timer__take_run_state__try",
        1,
    );
    let budget = fixture.replacen("if__var_budget_exceeded", "if__unsupported", 1);
    let receipt = fixture.replacen("var_context__field_output__or", "var_output__or", 1);
    let unsettled = fixture.replacen("\tStop\tError\t", "\tStop\tDone\t", 1);
    for (label, row) in [
        ("first route removed", rest),
        ("delivery before ownership", &reversed),
        ("missing run not mapped", &remapped),
        ("timer fields exchanged", &misrouted),
        ("timer driven before its run is taken", &premature),
        ("budget guard changed", &budget),
        ("receipt compared with itself", &receipt),
        ("failed delivery reported as done", &unsettled),
    ] {
        if compare(row, &routes).is_ok() {
            return Err(format!(
                "altered command delivery escaped detection: {label}"
            ));
        }
    }
    Ok(graph)
}

pub(super) fn check(root: &Path, commands: &[String]) -> Result<(), String> {
    let graph = graph(root, commands)?;
    let path = root.join("crates/vb_runtime/tests/fixtures/shard_handlers.tsv");
    let fixture = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rows = fixture.lines();
    for expected in &graph {
        if rows.next() != Some(expected.as_str()) {
            let key = expected
                .rsplit_once('\t')
                .map_or(expected.as_str(), |(id, _)| id);
            return Err(format!(
                "unbound handler change at {key}; review cargo dst handler-graph"
            ));
        }
    }
    if rows.next().is_some() {
        return Err("obsolete handler binding".into());
    }
    Ok(())
}

fn compare(fixture: &str, expected: &BTreeSet<String>) -> Result<(), String> {
    let mut rows = fixture.lines();
    for route in expected {
        let row = rows.next();
        if row != Some(route.as_str()) {
            return Err(format!(
                "ShardCommand route mismatch: production {route:?}, TLC {row:?}"
            ));
        }
    }
    if let Some(row) = rows.next() {
        return Err(format!("unbound TLC route {row:?}"));
    }
    Ok(())
}

fn routes(mut tree: Tree, commands: &[String]) -> Result<BTreeSet<String>, String> {
    let mut rows = BTreeSet::new();
    for command in commands {
        let group = single(take(&mut tree, "dispatch_command", command)?)?;
        let calls = take(&mut tree, &group, command)?;
        let (via, leaf) = match calls.as_slice() {
            [helper] if helper.starts_with("dispatch_") => {
                let leaf = take(&mut tree, helper, command)?;
                (helper.as_str(), leaf)
            }
            _ => ("Direct", calls),
        };
        let (first, second) = match leaf.as_slice() {
            [one] => (one.as_str(), "None"),
            [one, two] => (one.as_str(), two.as_str()),
            _ => {
                return Err(format!(
                    "unsupported ShardCommand::{command} route {leaf:?}"
                ));
            }
        };
        rows.insert(format!(
            "ShardDispatch\t{command}\t{group}\t{via}\t{first}\t{second}"
        ));
        if second != "None" {
            let outcomes = match first {
                "settle_delivery" | "deliver_bound_gate_decision" => vec![
                    ("Applied", "Done"),
                    ("Refused", "Done"),
                    ("RunEnded", "Done"),
                    ("Stop", "Error"),
                ],
                "require_pending_action_ownership" => vec![
                    ("Owned", second),
                    ("Refused", "Done"),
                    ("OwnershipError", "Error"),
                ],
                "handle_resume" => vec![
                    ("AlreadyRunning", second),
                    ("Resumed", "Done"),
                    ("ResumeError", "Error"),
                ],
                _ => return Err(format!("unmodeled guard {first}")),
            };
            for (decision, target) in outcomes {
                rows.insert(format!(
                    "ShardBranch\t{command}\t{first}\t{decision}\t{target}\t{second}"
                ));
            }
        }
    }
    if let Some((name, cases)) = tree.iter().find(|(_, cases)| !cases.is_empty()) {
        return Err(format!("unreachable dispatch arms in {name}: {cases:?}"));
    }
    Ok(rows)
}

fn single(mut calls: Vec<String>) -> Result<String, String> {
    if calls.len() != 1 {
        return Err(format!("ambiguous command group: {calls:?}"));
    }
    calls.pop().ok_or_else(|| "missing dispatch group".into())
}

fn take(tree: &mut Tree, method: &str, command: &str) -> Result<Vec<String>, String> {
    tree.get_mut(method)
        .and_then(|cases| cases.remove(command))
        .ok_or_else(|| format!("{method} has no binding for ShardCommand::{command}"))
}

fn cases(method: &syn::ImplItemFn, name: &str) -> Result<Cases, String> {
    let dispatch = match method.block.stmts.as_slice() {
        [
            Stmt::Item(Item::Use(import)),
            Stmt::Expr(Expr::Match(m), None),
        ] if name == "dispatch_command"
            && *import
                == syn::parse_quote!(
                    use ShardCommand::*;
                ) =>
        {
            m
        }
        [Stmt::Expr(Expr::Match(m), None), Stmt::Expr(tail, None)]
            if name != "dispatch_command" && *tail == syn::parse_quote!(Ok(true)) =>
        {
            m
        }
        _ => return Err(format!("{name}: unmodeled outer control flow")),
    };
    if !named(&dispatch.expr, "cmd")
        || method.attrs.iter().any(|attr| !attr.path().is_ident("doc"))
        || !dispatch.attrs.is_empty()
        || method.sig.asyncness.is_some()
    {
        return Err(format!("{name}: ambiguous or conditional command match"));
    }
    let mut cases = Cases::new();
    let arms = if name == "dispatch_command" {
        dispatch.arms.as_slice()
    } else {
        let (fallback, routes) = dispatch.arms.split_last().ok_or("empty command match")?;
        if *fallback != syn::parse_quote!(_ => return Err(Self::invalid_command_group()),) {
            return Err(format!("{name}: missing final command-group refusal"));
        }
        routes
    };
    for arm in arms {
        if arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err(format!("{name}: unmodeled conditional dispatch"));
        }
        let calls = arm_calls(&arm.body, name).map_err(|e| format!("{name}: {e}"))?;
        let mut patterns = vec![&arm.pat];
        while let Some(pattern) = patterns.pop() {
            let path = match pattern {
                Pat::Or(p) => {
                    patterns.extend(&p.cases);
                    continue;
                }
                Pat::Paren(p) => {
                    patterns.push(&p.pat);
                    continue;
                }
                Pat::Ident(p) => match &p.subpat {
                    Some((_, inner)) => {
                        patterns.push(inner);
                        continue;
                    }
                    None => {
                        bind(&mut cases, p.ident.to_string(), &calls)?;
                        continue;
                    }
                },
                Pat::Struct(p) => &p.path,
                Pat::Path(p) => &p.path,
                _ => return Err(format!("{name}: unsupported command pattern")),
            };
            let variant = path.segments.last().ok_or("missing command name")?;
            bind(&mut cases, variant.ident.to_string(), &calls)?;
        }
    }
    Ok(cases)
}

fn bind(cases: &mut Cases, command: String, calls: &[String]) -> Result<(), String> {
    if calls.is_empty() || cases.insert(command.clone(), calls.to_vec()).is_some() {
        return Err(format!("empty or duplicate ShardCommand::{command} arm"));
    }
    Ok(())
}

fn named(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Path(p) if p.path.is_ident(name))
}

fn arm_calls(body: &Expr, name: &str) -> Result<Vec<String>, String> {
    if let Expr::Block(block) = body {
        if !block.attrs.is_empty() || block.label.is_some() {
            return Err("conditional or labeled dispatch".into());
        }
        if let [Stmt::Expr(expr, _)] = block.block.stmts.as_slice() {
            return arm_calls(expr, name);
        }
        if *body
            == syn::parse_quote!({
                let resumed = self.handle_resume(run).map_err(RuntimeError::from)?;
                if resumed.status == crate::shard::ResumeStatus::AlreadyRunning {
                    self.drive_one_pending_run()?;
                }
            })
        {
            return Ok(vec!["handle_resume".into(), "drive_one_pending_run".into()]);
        }
        if *body
            == syn::parse_quote!({
                self.control.shutting_down = true;
                return Ok(false);
            })
        {
            return Ok(vec!["SetShuttingDown".into()]);
        }
        if settlement::is_cancel(body) {
            return Ok(vec!["settle_delivery".into(), "handle_cancel".into()]);
        }
        return Err("unmodeled dispatch block".into());
    }
    if let Expr::Match(m) = body {
        let calls = ownership_calls(m)?;
        if calls
            .last()
            .is_some_and(|handler| handler == "handle_action_failure")
        {
            let mut unchecked = m.clone();
            unchecked.expr = syn::parse_quote!(self.require_pending_action_ownership(ticket));
            if ownership_calls(&unchecked).is_ok() {
                return Err("failure accepted without frame preflight".into());
            }
        }
        return Ok(calls);
    }
    let expr = match body {
        Expr::Try(t) if t.attrs.is_empty() => &*t.expr,
        Expr::Return(r) if r.attrs.is_empty() => r.expr.as_deref().ok_or("empty return")?,
        _ => body,
    };
    let Expr::MethodCall(call) = expr else {
        return Err("unmodeled handler expression".into());
    };
    if !call.attrs.is_empty() || call.turbofish.is_some() {
        return Err("conditional or generic call".into());
    }
    if *body
        == syn::parse_quote!(
            self.handle_action_failure(ticket, failure)
                .map_err(Self::runtime_action_failure_error)?
        )
    {
        return Ok(vec!["handle_action_failure".into()]);
    }
    if !named(&call.receiver, "self") || !call.args.iter().all(simple_argument) {
        return Err("unmodeled receiver or argument".into());
    }
    let method = call.method.to_string();
    if method.starts_with("dispatch_") {
        if !matches!(call.args.first(), Some(arg) if call.args.len() == 1 && named(arg, "cmd"))
            || (name == "dispatch_command" && !matches!(body, Expr::MethodCall(_)))
            || (name != "dispatch_command" && !matches!(body, Expr::Return(_)))
        {
            return Err("incorrect command forwarding".into());
        }
    } else if !matches!(body, Expr::Try(_))
        && *body != syn::parse_quote!(self.handle_inspect(run, correlation))
    {
        return Err("handler result not propagated".into());
    }
    if method == "deliver_bound_gate_decision" {
        return Ok(vec![method, "submit_bound_gate_decision".into()]);
    }
    Ok(vec![method])
}

fn simple_argument(arg: &Expr) -> bool {
    match arg {
        Expr::Path(p) => p.attrs.is_empty() && p.path.get_ident().is_some(),
        Expr::Reference(r) => {
            r.attrs.is_empty() && r.mutability.is_none() && simple_argument(&r.expr)
        }
        Expr::Unary(u) => {
            u.attrs.is_empty() && matches!(u.op, syn::UnOp::Deref(_)) && simple_argument(&u.expr)
        }
        _ => false,
    }
}

fn ownership_calls(m: &syn::ExprMatch) -> Result<Vec<String>, String> {
    let [success, refusal, fatal] = m.arms.as_slice() else {
        return Err("missing ownership outcome".into());
    };
    if !m.attrs.is_empty()
        || !success.attrs.is_empty()
        || success.guard.is_some()
        || success.pat != syn::parse_quote!(Ok(()))
        || *refusal
            != syn::parse_quote!(Err(error) if error.is_action_ownership_refusal() => {
                self.trace_ring
                    .record_dropped_command_with_ticket(ticket.run, Some(ticket.seq.get()), error.to_string());
            })
        || *fatal != syn::parse_quote!(Err(error) => return Err(error),)
    {
        return Err("unmodeled ownership decision".into());
    }
    let handler = if *m.expr == syn::parse_quote!(self.require_pending_action_ownership(ticket))
        && *success.body == syn::parse_quote!(self.handle_action_completion(ticket, output)?)
    {
        "handle_action_completion"
    } else if *m.expr
        == syn::parse_quote!(
            self.require_pending_action_ownership(ticket)
                .and_then(|()| self.preflight_ipc_failure(ticket, &failure))
        )
        && *success.body == syn::parse_quote!(self.handle_action_failure(ticket, failure)?)
    {
        "handle_action_failure"
    } else {
        return Err("owned delivery not propagated".into());
    };
    Ok(vec![
        "require_pending_action_ownership".into(),
        handler.into(),
    ])
}

fn reject_wrong_branches() -> Result<(), String> {
    let shadowed: syn::ImplItemFn = syn::parse_quote! {
        fn dispatch_resolution(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
            match cmd {
                _ => return Err(Self::invalid_command_group()),
                ShardCommand::AskAnswered { answer } => self.handle_ask_answer(answer)?,
            }
            Ok(true)
        }
    };
    if cases(&shadowed, "dispatch_resolution").is_ok() {
        return Err("wildcard shadowed a bound route".into());
    }
    let misplaced: Expr = syn::parse_quote!(match self.require_pending_action_ownership(ticket) {
        Ok(()) => {}
        Err(error) if error.is_action_ownership_refusal() =>
            self.handle_action_completion(ticket, output)?,
        Err(error) => return Err(error),
    });
    let inverted: Expr = syn::parse_quote!({
        let resumed = self.handle_resume(run).map_err(RuntimeError::from)?;
        if resumed.status != crate::shard::ResumeStatus::AlreadyRunning {
            self.drive_one_pending_run()?;
        }
    });
    if arm_calls(&misplaced, "dispatch_ipc_action_delivery").is_ok()
        || arm_calls(&inverted, "dispatch_activation").is_ok()
    {
        return Err("same-order wrong-branch mutation escaped detection".into());
    }
    Ok(())
}
