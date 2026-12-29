use super::{Cases, named, settlement};
use syn::{Expr, Item, Pat, Stmt};

pub(super) fn cases(method: &syn::ImplItemFn, name: &str) -> Result<Cases, String> {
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

pub(super) fn reject_wrong_branches() -> Result<(), String> {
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
