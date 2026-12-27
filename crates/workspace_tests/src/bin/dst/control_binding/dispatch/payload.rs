use super::super::{parse_source, require_include};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use syn::{Expr, ImplItem, Item, Pat, Stmt, parse_quote};

pub(super) struct Bindings {
    fields: BTreeMap<String, Vec<String>>,
    pub(super) rows: BTreeSet<String>,
}

impl Bindings {
    pub(super) fn new(root: &Path, module: &syn::File) -> Result<Self, String> {
        require_include(module, "impl_parts/chunk_001/tick_drive.rs")?;
        let source = parse_source(
            root,
            "crates/vb_runtime/src/shard/impl_parts/chunk_001/tick_drive.rs",
        )?;
        tick(&source)?;
        let source = parse_source(root, "crates/vb_runtime/src/shard/types/commands.rs")?;
        let mut fields = BTreeMap::new();
        for item in source.items {
            let Item::Enum(command) = item else { continue };
            if command.ident != "ShardCommand" {
                continue;
            }
            for variant in command.variants {
                let mut names = Vec::new();
                for field in variant.fields {
                    if !field.attrs.is_empty() {
                        return Err(format!("conditional command field: {}", variant.ident));
                    }
                    names.push(field.ident.ok_or("unnamed command field")?.to_string());
                }
                fields.insert(variant.ident.to_string(), names);
            }
        }
        Ok(Self {
            fields,
            rows: BTreeSet::new(),
        })
    }

    pub(super) fn record(&mut self, method: &syn::ImplItemFn) -> Result<(), String> {
        let Some(Stmt::Expr(Expr::Match(dispatch), _)) = method.block.stmts.first() else {
            return Ok(());
        };
        for arm in &dispatch.arms {
            let (path, bindings) = match &arm.pat {
                Pat::Struct(pat) => (&pat.path, Some(pat)),
                Pat::Path(pat) => (&pat.path, None),
                Pat::Ident(pat) if pat.ident == "cmd" && pat.subpat.is_some() => continue,
                Pat::Wild(_) => continue,
                _ => return Err("unmodeled dispatch payload pattern".into()),
            };
            let command = path
                .segments
                .last()
                .ok_or("missing command")?
                .ident
                .to_string();
            let fields = self
                .fields
                .remove(&command)
                .ok_or_else(|| format!("duplicate or unknown handler for {command}"))?;
            let expected = if command == "ActionCompletedLegacy" {
                fields
                    .strip_suffix(&[String::from("step")])
                    .ok_or("legacy completion no longer carries step")?
            } else {
                fields.as_slice()
            };
            if let Some(pat) = bindings {
                if pat.fields.len() != expected.len() || pat.rest.is_some() != (command == "ActionCompletedLegacy")
                    || pat.fields.iter().zip(expected).any(|(field, name)| {
                        !field.attrs.is_empty() || field.colon_token.is_some()
                            || !matches!(&*field.pat, Pat::Ident(id) if id.ident == name && id.subpat.is_none() && id.by_ref.is_none() && id.mutability.is_none())
                    }) {
                    return Err(format!("unbound fields in {command}"));
                }
            } else if !fields.is_empty() {
                return Err(format!("lost payload in {command}"));
            }
            let policy = policy(&command, &arm.body, expected)?;
            let all = if fields.is_empty() {
                "Empty".into()
            } else {
                fields.join("__")
            };
            let forwarded = if expected.is_empty() {
                "Empty".into()
            } else {
                expected.join("__")
            };
            self.rows.insert(format!(
                "ShardPayload\t{command}\t{all}\t{forwarded}\t{policy}\tFinishQuota"
            ));
        }
        Ok(())
    }
}

fn policy(command: &str, body: &Expr, expected: &[String]) -> Result<&'static str, String> {
    if command == "IpcCancel" && *body == super::cancel_delivery() {
        return Ok("SettleDelivery");
    }
    let body = match body {
        Expr::Block(block) => match block.block.stmts.as_slice() {
            [Stmt::Expr(one, _)] => one,
            _ if command == "Shutdown" => return Ok("Stop"),
            _ if command == "Resume" => return Ok("ResumeOrDrive"),
            _ => return Err(format!("unbound handler block {command}")),
        },
        expr => expr,
    };
    if matches!(body, Expr::Match(_)) && matches!(command, "IpcActionCompleted" | "IpcActionFailed")
    {
        return Ok("CheckOwnership");
    }
    let expr = match body {
        Expr::Try(t) => &*t.expr,
        expr => expr,
    };
    let Expr::MethodCall(call) = expr else {
        return Err(format!("missing handler call {command}"));
    };
    if call.method == "map_err" && command == "RuntimeActionFailed" {
        return Ok("MapMissingRun");
    }
    if call.args.len() != expected.len()
        || call.args.iter().zip(expected).any(|(arg, name)| {
            let ident = match arg {
                Expr::Reference(r) if name == "inputs" || name == "action_contracts" => &*r.expr,
                Expr::Unary(u) if name == "command" && matches!(u.op, syn::UnOp::Deref(_)) => {
                    &*u.expr
                }
                expr => expr,
            };
            !super::named(ident, name)
        })
    {
        return Err(format!("wrong or reordered handler arguments in {command}"));
    }
    Ok(if command == "Inspect" {
        "Publish"
    } else {
        "Propagate"
    })
}

fn tick(source: &syn::File) -> Result<(), String> {
    let entry: syn::Block = parse_quote!({
        self.control.completion_capture.reset();
        self.tick_inner()
    });
    let choose: syn::Block = parse_quote!({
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
    });
    let fire: syn::Block = parse_quote!({
        let Some(timer) = self.due_timer() else {
            return Ok(());
        };
        self.handle_timer(timer.run, timer.generation, timer.deadline, timer.kind)
    });
    let consume: syn::Block = parse_quote!({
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
        let result = self.dispatch_command(cmd);
        self.finish_queued_quota(submit_run, result)
    });
    let failure: syn::Block = parse_quote!({
        match error {
            RuntimeError::RunNotFound => RuntimeError::InvalidActionCompletion,
            other => other,
        }
    });
    let mut expected = BTreeMap::from([
        ("tick", entry),
        ("tick_inner", choose),
        ("serve_due_timer", fire),
        ("serve_command", consume),
        ("runtime_action_failure_error", failure),
    ]);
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
            if let Some(body) = expected.remove(method.sig.ident.to_string().as_str())
                && (method.attrs.iter().any(|attr| !attr.path().is_ident("doc"))
                    || method.block != body)
            {
                return Err(format!("unbound queue transition in {}", method.sig.ident));
            }
        }
    }
    if expected.is_empty() {
        Ok(())
    } else {
        Err("missing queue dispatch boundary".into())
    }
}
