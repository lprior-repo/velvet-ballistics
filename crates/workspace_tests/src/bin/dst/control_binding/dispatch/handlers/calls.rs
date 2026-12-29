use super::{Calls, callbacks, excluded};
use quote::ToTokens;
use syn::{
    Expr,
    visit::{self, Visit},
};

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
