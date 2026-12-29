use super::super::source;
use super::{Dispatch, Leaf, Routing, last};
use quote::ToTokens;
use std::collections::BTreeSet;
use std::path::Path;
use syn::{Expr, Item, Pat, Stmt};

pub(super) fn production(root: &Path, rows: &mut BTreeSet<String>) -> Result<Routing, String> {
    let mut routes = Routing::default();
    let mut sources = BTreeSet::new();
    for (base, name) in [
        ("crates/vb_core/src", "engine.rs"),
        ("crates/vb_runtime/src/engine", "mod.rs"),
        ("crates/vb_runtime/src/primitives", "mod.rs"),
    ] {
        source::scan(&root.join(base), name, &mut |path, items| {
            let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
            if !sources.insert(relative.to_owned()) {
                return Ok(());
            }
            for item in items {
                if let Item::Fn(function) = item {
                    bind_dispatch(relative, function, &mut routes)?;
                }
            }
            rows.insert(format!(
                "EngineSource\t{}\t{}",
                relative.display(),
                source::digest(items)
            ));
            Ok(())
        })?;
    }
    Ok(routes)
}

fn selector(item: &syn::ItemFn) -> Result<Dispatch, String> {
    let [Stmt::Expr(Expr::Match(branches), None)] = item.block.stmts.as_slice() else {
        return Err(format!("unsupported selector body: {}", item.sig.ident));
    };
    let mut table = Dispatch::default();
    for arm in &branches.arms {
        if arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err(format!("conditional selector in {}", item.sig.ident));
        }
        let mut body = arm.body.as_ref();
        if let Expr::Block(block) = body {
            let [Stmt::Expr(value, None)] = block.block.stmts.as_slice() else {
                return Err("unexpected selector block".into());
            };
            body = value;
        }
        if let Expr::Call(call) = body {
            body = call.func.as_ref();
        }
        let Expr::Path(path) = body else {
            return Err("unsupported selector target".into());
        };
        table.insert(&arm.pat, &last(&path.path)?)?;
    }
    Ok(table)
}

fn bind_dispatch(path: &Path, function: &syn::ItemFn, routes: &mut Routing) -> Result<(), String> {
    let dispatch = function.sig.ident.to_string();
    if path.ends_with("execute/dispatch.rs") {
        match dispatch.as_str() {
            "dispatch_family" => routes.families = selector(function)?,
            "dispatch_kind" => routes.handlers = selector(function)?,
            _ => {}
        }
        return Ok(());
    }
    if path.ends_with("execute/dispatch/action_signal.rs")
        && dispatch == "dispatch_action_and_signal"
    {
        routes.signals = selector(function)?;
        return Ok(());
    }
    let (model, boundary) = match dispatch.as_str() {
        "execute_node" | "execute_boundary_node"
            if path.ends_with("vb_core/src/engine/step.rs") =>
        {
            ("scalar_drive", dispatch == "execute_boundary_node")
        }
        "dispatch_signal" | "dispatch_action"
            if path.ends_with("execute/dispatch/action_signal.rs") =>
        {
            ("suspend_drive", false)
        }
        "dispatch_for_each" if path.ends_with("execute/dispatch/iteration.rs") => {
            ("loop_drive", false)
        }
        "dispatch_together" if path.ends_with("execute/dispatch/iteration.rs") => {
            ("parallel_drive", false)
        }
        "dispatch_reduce" | "dispatch_repeat" if path.ends_with("execute/dispatch/compound.rs") => {
            ("loop_drive", false)
        }
        "dispatch_collect" if path.ends_with("execute/dispatch/compound.rs") => {
            ("collect_drive", false)
        }
        "dispatch_concurrent" if path.ends_with("execute/handlers_concurrent.rs") => {
            ("parallel_drive", false)
        }
        _ => return Ok(()),
    };
    let [Stmt::Expr(Expr::Match(branches), None)] = function.block.stmts.as_slice() else {
        return Err(format!("unsupported dispatch body: {dispatch}"));
    };
    for arm in &branches.arms {
        if arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err(format!("conditional dispatch in {dispatch}"));
        }
        let pattern = match &arm.pat {
            Pat::Struct(s) => &s.path,
            Pat::Path(p) => &p.path,
            Pat::Wild(_) | Pat::Ident(_) => continue,
            Pat::Or(_) if boundary => continue,
            _ => return Err(format!("unsupported dispatch pattern in {dispatch}")),
        };
        let kind = pattern
            .segments
            .last()
            .ok_or("empty node path")?
            .ident
            .to_string();
        if boundary && !matches!(kind.as_str(), "Jump" | "Finish") {
            continue;
        }
        let handler = format!("{dispatch}::{}", arm.body.to_token_stream());
        if routes
            .leaves
            .insert(
                kind.clone(),
                Leaf {
                    dispatch: dispatch.clone(),
                    model,
                    handler,
                },
            )
            .is_some()
        {
            return Err(format!("duplicate production drive route: {kind}"));
        }
    }
    Ok(())
}
