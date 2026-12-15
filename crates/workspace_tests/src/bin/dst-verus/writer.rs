//! Structural checks on the Rust call path outside the Verus proof.
use super::Check;
use std::fs;
use syn::{Expr, File, ImplItem, ImplItemFn, Item, Member, Pat, Stmt, Type, UseTree};

fn parse(path: &str) -> Result<File, Box<dyn std::error::Error>> {
    let source =
        fs::read_to_string(path).map_err(|error| format!("ERROR: cannot read {path}: {error}"))?;
    syn::parse_file(&source).map_err(|error| format!("ERROR: cannot parse {path}: {error}").into())
}

// A second cfg-selected module, inline replacement or path attribute can
// bypass the file checked by Verus. Require a single ordinary declaration.
pub(super) fn external_module(file: &File, name: &str) -> bool {
    let mut modules = file.items.iter().filter_map(|item| match item {
        Item::Mod(module) if module.ident == name => Some(module),
        _ => None,
    });
    matches!(modules.next(), Some(module) if module.attrs.is_empty() && module.content.is_none())
        && modules.next().is_none()
}

fn selector_import(item: &Item) -> bool {
    let Item::Use(import) = item else {
        return false;
    };
    let UseTree::Path(parent) = &import.tree else {
        return false;
    };
    let UseTree::Path(group) = parent.tree.as_ref() else {
        return false;
    };
    import.attrs.is_empty()
        && import.leading_colon.is_none()
        && parent.ident == "super"
        && group.ident == "group"
        && matches!(group.tree.as_ref(), UseTree::Name(name) if name.ident == "selected_flush_len")
}

fn named(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Path(path) if path.attrs.is_empty() && path.qself.is_none() && path.path.is_ident(name))
}

fn selector_args(call: &syn::ExprCall) -> bool {
    let mut args = call.args.iter();
    let (Some(Expr::Reference(state)), Some(Expr::Field(limit)), None) =
        (args.next(), args.next(), args.next())
    else {
        return false;
    };
    state.attrs.is_empty()
        && state.mutability.is_none()
        && named(&state.expr, "state")
        && limit.attrs.is_empty()
        && named(&limit.base, "self")
        && matches!(&limit.member, Member::Named(field) if field == "batch_size")
}

fn binding<'a>(stmt: &'a Stmt, name: &str, mutable: bool) -> Option<&'a Expr> {
    let Stmt::Local(local) = stmt else {
        return None;
    };
    let Pat::Ident(id) = &local.pat else {
        return None;
    };
    let init = local.init.as_ref()?;
    (local.attrs.is_empty()
        && id.attrs.is_empty()
        && id.ident == name
        && id.by_ref.is_none()
        && id.subpat.is_none()
        && id.mutability.is_some() == mutable
        && init.diverge.is_none())
    .then_some(init.expr.as_ref())
}

fn selects_length(method: &ImplItemFn) -> bool {
    let [state, length, ..] = method.block.stmts.as_slice() else {
        return false;
    };
    let Some(Expr::Try(select)) = binding(length, "length", false) else {
        return false;
    };
    let Expr::Call(call) = select.expr.as_ref() else {
        return false;
    };
    method.attrs.is_empty()
        && binding(state, "state", true).is_some()
        && select.attrs.is_empty()
        && call.attrs.is_empty()
        && named(&call.func, "selected_flush_len")
        && selector_args(call)
}

fn arguments<'a>(expr: &'a Expr, name: &str) -> Option<Vec<&'a Expr>> {
    let Expr::Call(call) = expr else { return None };
    (call.attrs.is_empty() && named(&call.func, name)).then(|| call.args.iter().collect())
}

fn try_arguments<'a>(stmt: &'a Stmt, local: &str, function: &str) -> Option<Vec<&'a Expr>> {
    let Expr::Try(expr) = binding(stmt, local, false)? else {
        return None;
    };
    if !expr.attrs.is_empty() {
        return None;
    }
    arguments(&expr.expr, function)
}

fn state_ref(expr: &Expr, mutable: bool) -> bool {
    matches!(expr, Expr::Reference(r) if r.attrs.is_empty() && r.mutability.is_some() == mutable && named(&r.expr, "state"))
}

fn empty_batch(branch: &syn::ExprIf) -> bool {
    let Expr::Binary(condition) = &*branch.cond else {
        return false;
    };
    branch.attrs.is_empty()
        && branch.else_branch.is_none()
        && condition.attrs.is_empty()
        && matches!(condition.op, syn::BinOp::Eq(_))
        && named(&condition.left, "length")
        && matches!(&*condition.right, Expr::Lit(syn::ExprLit { attrs, lit: syn::Lit::Int(n), .. })
            if attrs.is_empty() && n.base10_digits() == "0")
}

// Match the straight-line production statements, including both test hooks.
// An extra local between selection and retirement could shadow the checked length.
fn preserves_length(method: &ImplItemFn) -> bool {
    let [
        _,
        _,
        Stmt::Expr(Expr::If(branch), _),
        pending,
        guard,
        prepare,
        Stmt::Expr(..),
        Stmt::Expr(Expr::Try(commit), Some(_)),
        Stmt::Expr(..),
        Stmt::Expr(result, None),
    ] = method.block.stmts.as_slice()
    else {
        return false;
    };
    let Some(bytes) = try_arguments(pending, "pending_bytes", "pending_bytes_after_retirement")
    else {
        return false;
    };
    let Some(batch) = try_arguments(prepare, "prepared", "prepare_batch") else {
        return false;
    };
    let Some(done) = arguments(&commit.expr, "commit_prepared") else {
        return false;
    };
    let Some(ok) = arguments(result, "Ok") else {
        return false;
    };
    let [retire] = ok.as_slice() else {
        return false;
    };
    let Some(retired) = arguments(retire, "retire_committed") else {
        return false;
    };
    empty_batch(branch)
        && commit.attrs.is_empty()
        && binding(guard, "_write_guard", false).is_some()
        && matches!(bytes.as_slice(), [state, len] if state_ref(state, false) && named(len, "length"))
        && matches!(batch.as_slice(), [state, journal, len, mode, _] if state_ref(state, false) && named(journal, "journal") && named(len, "length") && named(mode, "durability"))
        && matches!(done.as_slice(), [prepared, journal] if named(prepared, "prepared") && named(journal, "journal"))
        && matches!(retired.as_slice(), [state, len, bytes] if state_ref(state, true) && named(len, "length") && named(bytes, "pending_bytes"))
}

fn durable_dispatch(method: &ImplItemFn) -> bool {
    let [Stmt::Expr(Expr::MethodCall(call), None)] = method.block.stmts.as_slice() else {
        return false;
    };
    let mut args = call.args.iter();
    let (Some(journal), Some(Expr::Path(mode)), None) = (args.next(), args.next(), args.next())
    else {
        return false;
    };
    let mut path = mode.path.segments.iter();
    method.attrs.is_empty()
        && call.attrs.is_empty()
        && named(&call.receiver, "self")
        && call.method == "flush_batch_with_durability"
        && named(journal, "journal")
        && mode.qself.is_none()
        && mode.path.leading_colon.is_none()
        && path.next().is_some_and(|s| s.ident == "FlushDurability")
        && path.next().is_some_and(|s| s.ident == "SyncAll")
        && path.next().is_none()
}

fn queue_method<'a>(file: &'a File, name: &str) -> Option<&'a ImplItemFn> {
    let mut methods = file.items.iter().filter_map(|item| match item {
        Item::Impl(block) if block.attrs.is_empty() && block.trait_.is_none()
            && matches!(block.self_ty.as_ref(), Type::Path(p) if p.path.is_ident("JournalWriterQueue")) => Some(block),
        _ => None,
    }).flat_map(|block| &block.items).filter_map(|item| match item {
        ImplItem::Fn(method) if method.sig.ident == name => Some(method),
        _ => None,
    });
    let method = methods.next()?;
    methods.next().is_none().then_some(method)
}

fn check_flush(file: &File) -> Check {
    if file
        .items
        .iter()
        .filter(|item| selector_import(item))
        .count()
        != 1
    {
        return Err("ERROR: queue flush selector import mismatch".into());
    }
    if !queue_method(file, "flush_batch_durable").is_some_and(durable_dispatch) {
        return Err("ERROR: queue durable flush dispatch mismatch".into());
    }
    let method = queue_method(file, "flush_batch_with_durability")
        .filter(|m| selects_length(m))
        .ok_or("ERROR: queue flush selection wiring mismatch")?;
    if !preserves_length(method) {
        return Err("ERROR: queue selected length use mismatch".into());
    }
    Ok(())
}

pub(super) fn check(queue: &str, writer: &str, flush: &str) -> Check {
    let parent = parse(writer)?;
    if !external_module(&parse(queue)?, "writer")
        || !external_module(&parent, "group")
        || !external_module(&parent, "flush")
    {
        return Err("ERROR: queue parent module mismatch".into());
    }
    check_flush(&parse(flush)?)
}
