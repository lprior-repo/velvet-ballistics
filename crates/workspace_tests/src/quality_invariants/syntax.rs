use std::collections::HashSet;

use syn::visit::{self, Visit};
use syn::{
    Attribute, Expr, ExprMacro, ExprMethodCall, GenericArgument, ImplItem, Item, ItemFn, ItemMod,
    Local, Meta, Pat, Path, PathArguments, StmtMacro, Type, TypePath,
};

mod paths;
use paths::{call_tail, path_tail, use_words};

const RUNTIME_WORDS: &[(&str, &str)] = &[
    ("yaml", "no_runtime_yaml"),
    ("saphyr", "no_runtime_yaml"),
    ("parse_workflow_source", "no_runtime_yaml"),
    ("json", "no_runtime_json"),
    ("http", "no_runtime_http"),
    ("hyper", "no_runtime_http"),
    ("reqwest", "no_runtime_http"),
    ("axum", "no_runtime_http"),
    ("actix", "no_runtime_http"),
];

#[derive(Default)]
struct Scan {
    runtime: bool,
    hot: bool,
    context: Vec<String>,
    unreserved: HashSet<String>,
    findings: Vec<(&'static str, String)>,
}

impl Scan {
    fn record(&mut self, id: &'static str, detail: impl Into<String>) {
        let ctx = self.context.last().map_or("<file>", String::as_str);
        self.findings
            .push((id, format!("{ctx}: {}", detail.into())));
    }

    fn attr_skips(attrs: &[Attribute]) -> bool {
        attrs.iter().any(|attr| match &attr.meta {
            Meta::Path(path) => matches!(path_tail(path).as_str(), "test" | "proof" | "proptest"),
            Meta::List(list) => {
                list.path.is_ident("cfg")
                    && matches!(
                        list.tokens.to_string().as_str(),
                        "test" | "kani" | "flux" | "verus"
                    )
            }
            Meta::NameValue(_) => false,
        })
    }

    fn check_words(&mut self, segments: impl Iterator<Item = String>) {
        for segment in segments {
            let lowered = segment.to_lowercase();
            if let Some(&(word, id)) = RUNTIME_WORDS
                .iter()
                .find(|(needle, _)| lowered.contains(needle))
            {
                self.record(id, format!("runtime segment `{segment}` carries `{word}`"));
            }
        }
    }

    fn check_string_map(&mut self, path: &Path) {
        let Some(last) = path.segments.last() else {
            return;
        };
        if !self.runtime || last.ident != "HashMap" {
            return;
        }
        let PathArguments::AngleBracketed(args) = &last.arguments else {
            return;
        };
        if args.args.first().is_some_and(|arg| {
            matches!(
                arg,
                GenericArgument::Type(Type::Path(inner)) if path_tail(&inner.path) == "String"
            )
        }) {
            self.record("no_hot_path_allocation", "HashMap<String, _> map");
        }
    }

    fn check_macro(&mut self, path: &Path) {
        if self.runtime {
            self.check_words(path.segments.iter().map(|s| s.ident.to_string()));
        }
        let tail = path_tail(path);
        if self.hot && matches!(tail.as_str(), "format" | "println" | "eprintln" | "dbg") {
            self.record("no_hot_path_formatting", format!("`{tail}!` in hot path"));
        } else if matches!(
            tail.as_str(),
            "panic" | "todo" | "unimplemented" | "unreachable"
        ) {
            self.record("no_panic_in_first_party", format!("`{tail}!` panics"));
        }
    }

    fn check_method_call(&mut self, call: &ExprMethodCall) {
        let method = call.method.to_string();
        if method == "get_unchecked" || method == "get_unchecked_mut" {
            self.record("no_unchecked_indexing", "unchecked access");
        }
        if method == "unwrap" || method == "expect" {
            let id = if self.hot {
                "no_unwrap_in_hot_path"
            } else {
                "no_panic_in_first_party"
            };
            self.record(id, format!("`.{method}()` in first-party code"));
        }
        if method.starts_with("wrapping_")
            || method.starts_with("overflowing_")
            || method.starts_with("unchecked_")
            || method == "offset"
        {
            self.record("no_unchecked_arithmetic", format!("{method} arithmetic"));
        }
        if self.hot
            && let Expr::Path(path) = &*call.receiver
            && let Some(ident) = path.path.get_ident()
        {
            let name = ident.to_string();
            match method.as_str() {
                "reserve" | "reserve_exact" | "try_reserve" | "try_reserve_exact" => {
                    self.unreserved.remove(&name);
                }
                "push" | "push_str" | "extend" if self.unreserved.contains(&name) => {
                    self.record(
                        "no_hot_path_allocation",
                        format!("`{name}.{method}` no prior reserve"),
                    );
                }
                _ => {}
            }
        }
    }

    fn function(&mut self, name: String, attrs: &[Attribute], visit: impl FnOnce(&mut Self)) {
        if Self::attr_skips(attrs) {
            return;
        }
        let outer = std::mem::take(&mut self.unreserved);
        let hot = self.hot;
        self.hot &= !attrs.iter().any(|attr| attr.path().is_ident("cold"));
        self.context.push(name);
        visit(self);
        self.context.pop();
        self.hot = hot;
        self.unreserved = outer;
    }
}

impl<'ast> Visit<'ast> for Scan {
    fn visit_local(&mut self, node: &'ast Local) {
        let pat = match &node.pat {
            Pat::Type(typed) => &*typed.pat,
            other => other,
        };
        visit::visit_local(self, node);
        let Some(init) = &node.init else { return };
        if self.hot
            && let Pat::Ident(bind) = pat
        {
            let name = bind.ident.to_string();
            self.unreserved.remove(&name);
            if call_tail(&init.expr).is_some_and(|(base, tail)| {
                matches!(base.as_str(), "Vec" | "String")
                    && matches!(tail.as_str(), "new" | "default")
            }) || matches!(&*init.expr, Expr::Macro(mac) if path_tail(&mac.mac.path) == "vec")
            {
                self.unreserved.insert(name);
            }
        }
        if matches!(pat, Pat::Wild(_))
            && matches!(init.expr.as_ref(), Expr::Call(_) | Expr::MethodCall(_))
        {
            self.record("no_ignored_result", "discarded call result");
        }
    }

    fn visit_item(&mut self, node: &'ast Item) {
        match node {
            Item::Use(item) if !Self::attr_skips(&item.attrs) && self.runtime => {
                self.check_words(use_words(&item.tree).into_iter());
            }
            Item::Impl(item) if !Self::attr_skips(&item.attrs) && item.unsafety.is_some() => {
                self.record("no_unsafe_in_first_party", "implementation marked unsafe");
            }
            _ => {}
        }
        visit::visit_item(self, node);
    }

    fn visit_item_mod(&mut self, node: &'ast ItemMod) {
        if Self::attr_skips(&node.attrs) {
            return;
        }
        visit::visit_item_mod(self, node);
    }

    fn visit_item_fn(&mut self, node: &'ast ItemFn) {
        self.function(node.sig.ident.to_string(), &node.attrs, |scan| {
            visit::visit_item_fn(scan, node)
        });
    }

    fn visit_impl_item(&mut self, node: &'ast ImplItem) {
        let ImplItem::Fn(item) = node else {
            visit::visit_impl_item(self, node);
            return;
        };
        self.function(item.sig.ident.to_string(), &item.attrs, |scan| {
            visit::visit_impl_item(scan, node)
        });
    }

    fn visit_expr(&mut self, node: &'ast Expr) {
        match node {
            Expr::Unsafe(_) => self.record("no_unsafe_in_first_party", "unsafe block"),
            Expr::Index(_) => self.record("no_unchecked_indexing", "indexing or slicing"),
            Expr::Cast(_) => self.record("no_unchecked_casts", "`as` cast"),
            Expr::MethodCall(call) => self.check_method_call(call),
            Expr::Call(_)
                if call_tail(node).is_some_and(|(base, method)| {
                    base == "slice"
                        && matches!(method.as_str(), "from_raw_parts" | "from_raw_parts_mut")
                }) =>
            {
                self.record("no_unchecked_indexing", "raw slice construction")
            }
            Expr::Call(_)
                if self.hot
                    && call_tail(node).is_some_and(|(base, method)| {
                        matches!(base.as_str(), "Box" | "String") && method == "new"
                    }) =>
            {
                self.record("no_hot_path_allocation", "heap construction in hot path")
            }
            Expr::Path(expr) if self.runtime && expr.path.segments.len() > 1 => {
                self.check_words(expr.path.segments.iter().map(|s| s.ident.to_string()));
            }
            _ => {}
        }
        visit::visit_expr(self, node);
    }

    fn visit_type_path(&mut self, node: &'ast TypePath) {
        self.check_string_map(&node.path);
        if self.runtime {
            self.check_words(node.path.segments.iter().map(|seg| seg.ident.to_string()));
        }
        visit::visit_type_path(self, node);
    }

    fn visit_expr_macro(&mut self, node: &'ast ExprMacro) {
        if !Self::attr_skips(&node.attrs) {
            self.check_macro(&node.mac.path);
        }
        visit::visit_expr_macro(self, node);
    }

    fn visit_stmt_macro(&mut self, node: &'ast StmtMacro) {
        if !Self::attr_skips(&node.attrs) {
            self.check_macro(&node.mac.path);
        }
        visit::visit_stmt_macro(self, node);
    }
}

pub(super) fn inspect(file: &syn::File, runtime: bool, hot: bool) -> Vec<(&'static str, String)> {
    let mut scan = Scan {
        runtime,
        hot,
        ..Default::default()
    };
    scan.visit_file(file);
    scan.findings
}
