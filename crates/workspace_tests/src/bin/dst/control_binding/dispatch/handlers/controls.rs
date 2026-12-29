use quote::ToTokens;
use syn::{
    BinOp, Expr,
    visit::{self, Visit},
};

#[derive(Default)]
pub(super) struct Controls {
    pub(super) events: Vec<String>,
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

pub(super) fn reject_changed_retry_capture() -> Result<(), String> {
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

    pub(super) fn guard(&mut self, expr: &Expr) {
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
