use super::{Check, binding, named};
use syn::visit::{self, Visit};
use syn::{Expr, ImplItemFn, Stmt};

fn called_as(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Path(path)
        if path.attrs.is_empty()
            && path.qself.is_none()
            && path.path.segments.last().is_some_and(|segment| segment.ident == name))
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

pub(super) fn preserves_length(method: &ImplItemFn) -> Check {
    let commit_index = method.block.stmts.iter().position(|stmt| {
        matches!(
            stmt,
            Stmt::Expr(Expr::Try(expr), Some(_))
                if arguments(&expr.expr, "commit_prepared").is_some()
        )
    });
    if commit_index.is_some_and(|commit| {
        method
            .block
            .stmts
            .iter()
            .take(commit)
            .any(|stmt| calls_in_statement(stmt, "retire_committed"))
    }) {
        return Err("ERROR: queue commit/retirement ordering mismatch".into());
    }
    let [
        _,
        _,
        Stmt::Expr(Expr::If(branch), _),
        pending,
        guard,
        prepare,
        before_commit,
        Stmt::Expr(Expr::Try(commit), Some(_)),
        after_commit,
        Stmt::Expr(result, None),
    ] = method.block.stmts.as_slice()
    else {
        return Err("ERROR: queue selected length use mismatch".into());
    };
    if !selected_flush_dataflow(branch, pending, guard, prepare, commit, result) {
        return Err("ERROR: queue selected length use mismatch".into());
    }
    if !test_crash_cut(before_commit, "before_commit")
        || !test_crash_cut(after_commit, "after_commit")
    {
        return Err("ERROR: queue crash cut ordering mismatch".into());
    }
    Ok(())
}

fn selected_flush_dataflow(
    branch: &syn::ExprIf,
    pending: &Stmt,
    guard: &Stmt,
    prepare: &Stmt,
    commit: &syn::ExprTry,
    result: &Expr,
) -> bool {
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
        && *guard
            == syn::parse_quote! {
                let _write_guard = journal.write_lock.lock().map_err(|_| JournalError::WriteLockPoisoned)?;
            }
        && matches!(bytes.as_slice(), [state, len] if state_ref(state, false) && named(len, "length"))
        && matches!(batch.as_slice(), [state, journal, len, mode, cap]
            if state_ref(state, false) && named(journal, "journal") && named(len, "length")
                && named(mode, "durability") && **cap == syn::parse_quote!(self.max_event_payload_bytes))
        && matches!(done.as_slice(), [prepared, journal] if named(prepared, "prepared") && named(journal, "journal"))
        && matches!(retired.as_slice(), [state, len, bytes] if state_ref(state, true) && named(len, "length") && named(bytes, "pending_bytes"))
}

fn calls_in_statement(stmt: &Stmt, name: &str) -> bool {
    struct CallFinder<'a> {
        name: &'a str,
        found: bool,
    }

    impl<'ast> Visit<'ast> for CallFinder<'_> {
        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            self.found |= called_as(&call.func, self.name);
            visit::visit_expr_call(self, call);
        }
    }

    let mut finder = CallFinder { name, found: false };
    finder.visit_stmt(stmt);
    finder.found
}

fn test_crash_cut(stmt: &Stmt, name: &str) -> bool {
    let Stmt::Expr(Expr::Call(call), Some(_)) = stmt else {
        return false;
    };
    let [attribute] = call.attrs.as_slice() else {
        return false;
    };
    let Expr::Path(function) = call.func.as_ref() else {
        return false;
    };
    let path = &function.path;
    attribute.path().is_ident("cfg")
        && attribute
            .parse_args::<syn::Ident>()
            .is_ok_and(|condition| condition == "test")
        && function.attrs.is_empty()
        && function.qself.is_none()
        && path.leading_colon.is_none()
        && path
            .segments
            .iter()
            .map(|segment| &segment.ident)
            .eq(["super", "crash_dst", name])
        && path
            .segments
            .iter()
            .all(|segment| matches!(&segment.arguments, syn::PathArguments::None))
        && call.args.is_empty()
}
