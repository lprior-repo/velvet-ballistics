//! Follow discarded expression values, not arbitrary calls in their arguments.
use super::{Found, Source};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Ident, Stmt};

struct Discards<'a> {
    source: &'a Source,
    found: &'a mut Vec<Found>,
    prefix: usize,
}

pub(super) fn inspect(source: &Source, found: &mut Vec<Found>) -> Result<(), String> {
    // include! sources can consist of an expression or a list of statements.
    let wrapper = "fn fragment() {";
    let (file, prefix) = match syn::parse_file(&source.text) {
        Ok(file) => (file, 0),
        Err(original) => {
            let wrapped = format!("{wrapper}{} }}", source.text);
            let file = syn::parse_file(&wrapped).map_err(|_| original.to_string())?;
            (file, wrapper.len())
        }
    };
    Discards {
        source,
        found,
        prefix,
    }
    .visit_file(&file);
    Ok(())
}

impl<'ast> Visit<'ast> for Discards<'_> {
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        if let Stmt::Local(local) = stmt
            && matches!(local.pat, syn::Pat::Wild(_))
            && let Some(init) = &local.init
        {
            self.explicit("DISCARD-002", local.let_token.span, &init.expr);
        }
        if let Stmt::Expr(expr, Some(_)) = stmt {
            self.discard(expr);
        }
        visit::visit_stmt(self, stmt);
    }

    fn visit_expr_assign(&mut self, expr: &'ast syn::ExprAssign) {
        if matches!(*expr.left, Expr::Infer(_)) {
            self.explicit("DISCARD-002", expr.left.span(), &expr.right);
        }
        visit::visit_expr_assign(self, expr);
    }

    fn visit_expr_call(&mut self, expr: &'ast syn::ExprCall) {
        if let Expr::Path(path) = &*expr.func
            && let Some(name) = path.path.segments.last()
            && name.ident == "drop"
            && let Some(arg) = expr.args.first()
        {
            self.explicit("DISCARD-005", name.ident.span(), arg);
        }
        visit::visit_expr_call(self, expr);
    }
}

impl Discards<'_> {
    fn explicit(&mut self, class: &'static str, span: proc_macro2::Span, expr: &Expr) {
        let offset = span.byte_range().start.saturating_sub(self.prefix);
        if self
            .found
            .iter()
            .any(|f| f.offset == offset && f.class == class)
        {
            return;
        }
        let start = self.found.len();
        self.discard(expr);
        if self.found.len() > start {
            self.found.truncate(start);
            self.found.push(Found { class, offset });
        }
    }

    fn tail(&mut self, block: &Block) {
        if let Some(Stmt::Expr(expr, None)) = block.stmts.last() {
            self.discard(expr);
        }
    }

    fn discard(&mut self, expr: &Expr) {
        match expr {
            Expr::Block(b) => self.tail(&b.block),
            Expr::Unsafe(b) => self.tail(&b.block),
            Expr::Paren(p) => self.discard(&p.expr),
            Expr::Await(a) => self.discard(&a.base),
            Expr::If(i) => {
                self.tail(&i.then_branch);
                if let Some((_, other)) = &i.else_branch {
                    self.discard(other);
                }
            }
            Expr::Match(m) => m.arms.iter().for_each(|a| self.discard(&a.body)),
            Expr::Call(c) => {
                if let Expr::Path(p) = &*c.func
                    && let Some(s) = p.path.segments.last()
                {
                    self.call(&s.ident, false);
                }
            }
            Expr::MethodCall(m) => self.method(m),
            _ => {}
        }
    }

    fn method(&mut self, m: &syn::ExprMethodCall) {
        match m.method.to_string().as_str() {
            "map" | "map_err" | "and_then" | "or_else" | "inspect" | "inspect_err" => {
                self.discard(&m.receiver);
            }
            _ => self.call(&m.method, journal_receiver(&m.receiver)),
        }
    }

    fn call(&mut self, ident: &Ident, journal: bool) {
        let name = ident.to_string();
        let durable = ["flush", "append_", "commit_", "persist_", "sync_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
            || matches!(
                name.as_str(),
                "commit"
                    | "persist"
                    | "put_blob"
                    | "put_workflow_source"
                    | "put_compiled_ir"
                    | "write_snapshot"
                    | "replay_journal"
            );
        let offset = ident.span().byte_range().start.saturating_sub(self.prefix);
        if (journal || durable) && !self.source.is_test(offset) {
            self.found.push(Found {
                class: "DISCARD-001",
                offset,
            });
        }
    }
}

fn journal_receiver(expr: &Expr) -> bool {
    match expr {
        Expr::Path(path) => path
            .path
            .segments
            .last()
            .is_some_and(|s| s.ident == "journal"),
        Expr::Field(field) => matches!(&field.member, syn::Member::Named(id) if id == "journal"),
        Expr::Paren(p) => journal_receiver(&p.expr),
        Expr::Reference(r) => journal_receiver(&r.expr),
        _ => false,
    }
}
