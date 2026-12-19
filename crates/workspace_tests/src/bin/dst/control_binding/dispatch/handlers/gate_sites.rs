use super::{BTreeSet, excluded};
use quote::ToTokens;
use syn::{
    Expr, ImplItem, Item, Member, Type,
    visit::{self, Visit},
};

pub(super) fn collect(items: &[Item], graph: &mut BTreeSet<String>) -> Result<(), String> {
    for item in items {
        match item {
            Item::Fn(f) if !excluded(&f.attrs) => record("free", &f.sig, &f.block, graph)?,
            Item::Impl(block) if !excluded(&block.attrs) => {
                let owner = match &*block.self_ty {
                    Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
                    _ => None,
                };
                for member in &block.items {
                    if let ImplItem::Fn(f) = member
                        && !excluded(&f.attrs)
                    {
                        record(owner.as_deref().unwrap_or("other"), &f.sig, &f.block, graph)?;
                    }
                }
            }
            Item::Trait(t) if !excluded(&t.attrs) => {
                for member in &t.items {
                    if let syn::TraitItem::Fn(f) = member
                        && !excluded(&f.attrs)
                        && let Some(b) = &f.default
                    {
                        record(&t.ident.to_string(), &f.sig, b, graph)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn record(
    owner: &str,
    sig: &syn::Signature,
    block: &syn::Block,
    graph: &mut BTreeSet<String>,
) -> Result<(), String> {
    let mut sites = Sites::default();
    sites.visit_block(block);
    if let Some(detail) = sites.unsupported {
        return Err(format!(
            "unresolved gate effect {owner}::{}: {detail}",
            sig.ident
        ));
    }
    if !sites.events.is_empty() {
        let key = format!(
            "ShardGateSite\t{owner}__{}\t{}",
            sig.ident,
            sites.events.join("__")
        );
        if !graph.insert(key) {
            return Err(format!("duplicate gate site {owner}::{}", sig.ident));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Sites {
    events: Vec<String>,
    unsupported: Option<String>,
}

fn gate(member: &Member) -> Option<&'static str> {
    match member {
        Member::Named(n) if n == "open_gates" => Some("legacy"),
        Member::Named(n) if n == "bound_open_gates" => Some("bound"),
        _ => None,
    }
}

impl<'ast> Visit<'ast> for Sites {
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if let Expr::Field(field) = &*call.receiver
            && let Some(kind) = gate(&field.member)
        {
            self.visit_expr(&field.base);
            for arg in &call.args {
                self.visit_expr(arg);
            }
            match call.method.to_string().as_str() {
                "get" | "contains_key" | "values" | "len" => {}
                operation => self.events.push(format!("{kind}_{operation}")),
            }
        } else {
            visit::visit_expr_method_call(self, call);
        }
    }

    fn visit_expr_assign(&mut self, assign: &'ast syn::ExprAssign) {
        if let Expr::Field(field) = &*assign.left
            && let Some(kind) = gate(&field.member)
        {
            self.visit_expr(&assign.right);
            self.visit_expr(&field.base);
            self.events.push(format!("{kind}_replace"));
        } else {
            visit::visit_expr_assign(self, assign);
            if let Expr::Field(field) = &*assign.left
                && matches!(&field.member, Member::Named(n) if n == "delegated_to")
            {
                self.events.push("delegate".into());
            }
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Expr::Path(p) = &*call.func
            && p.path == syn::parse_quote!(core::mem::take)
            && call.args.len() == 1
            && let Some(Expr::Reference(arg)) = call.args.first()
            && arg.mutability.is_some()
            && let Expr::Field(field) = &*arg.expr
            && let Some(kind) = gate(&field.member)
        {
            self.visit_expr(&field.base);
            self.events.push(format!("{kind}_take"));
        } else {
            visit::visit_expr_call(self, call);
        }
    }

    fn visit_expr_field(&mut self, field: &'ast syn::ExprField) {
        if gate(&field.member).is_some() {
            self.unsupported = Some(field.to_token_stream().to_string());
        }
        visit::visit_expr_field(self, field);
    }

    fn visit_field_pat(&mut self, field: &'ast syn::FieldPat) {
        if gate(&field.member).is_some() {
            self.unsupported = Some(field.to_token_stream().to_string());
        }
        visit::visit_field_pat(self, field);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if mac
            .tokens
            .to_string()
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|t| matches!(t, "open_gates" | "bound_open_gates"))
        {
            self.unsupported = Some(mac.path.to_token_stream().to_string());
        }
    }
}

#[test]
fn registry_access_cannot_escape_through_helpers_or_aliases() {
    let mut graph = BTreeSet::new();
    let f = syn::parse_quote!(
        fn cleanup(s: &mut Shard) {
            s.open_gates.clear();
        }
    );
    assert!(collect(&[f], &mut graph).is_ok());
    assert!(graph.contains("ShardGateSite\tfree__cleanup\tlegacy_clear"));
    for f in [
        syn::parse_quote!(
            fn extract(s: &mut Shard) {
                let other = &mut s.bound_open_gates;
                other.clear();
            }
        ),
        syn::parse_quote!(
            fn destructure(s: Shard) {
                let Shard { open_gates, .. } = s;
            }
        ),
        syn::parse_quote!(
            fn hidden(s: &mut Shard) {
                mutate!(s.open_gates);
            }
        ),
    ] {
        assert!(collect(&[f], &mut graph).is_err());
    }
}
