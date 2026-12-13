//! AST invariant scanning over production `syn` paths (MASTER §76.5).
use std::collections::HashSet;

use syn::visit::{self, Visit};
use syn::{
    Attribute, Block, Expr, ExprMacro, ExprMethodCall, GenericArgument, ImplItem, Item, ItemFn,
    ItemMod, Local, Meta, Pat, Path, PathArguments, StmtMacro, Type, TypePath, UseTree,
};

const RUNTIME_WORDS: &[(&str, &str)] = &[
    ("yaml", "no_runtime_yaml"),
    ("saphyr", "no_runtime_yaml"),
    ("workflow_source", "no_runtime_yaml"),
    ("json", "no_runtime_json"),
    ("http", "no_runtime_http"),
    ("hyper", "no_runtime_http"),
    ("reqwest", "no_runtime_http"),
    ("axum", "no_runtime_http"),
    ("actix", "no_runtime_http"),
];

fn path_tail(path: &Path) -> String {
    path.segments
        .last()
        .map_or_else(String::new, |seg| seg.ident.to_string())
}

fn call_tail(expr: &Expr) -> Option<(String, String)> {
    let Expr::Call(call) = expr else {
        return None;
    };
    let Expr::Path(path) = &*call.func else {
        return None;
    };
    let mut rev = path.path.segments.iter().rev();
    let (tail, base) = (rev.next(), rev.next());
    Some((base?.ident.to_string(), tail?.ident.to_string()))
}

fn use_words(tree: &UseTree) -> Vec<String> {
    match tree {
        UseTree::Path(branch) => vec![branch.ident.to_string()]
            .into_iter()
            .chain(use_words(&branch.tree))
            .collect(),
        UseTree::Name(name) => vec![name.ident.to_string()],
        UseTree::Rename(rename) => vec![rename.ident.to_string()],
        UseTree::Glob(_) => Vec::new(),
        UseTree::Group(group) => group.items.iter().flat_map(use_words).collect(),
    }
}

#[derive(Default)]
struct Scan {
    runtime: bool,
    hot: bool,
    collecting: bool,
    context: Vec<String>,
    reserved: HashSet<String>,
    unreserved: HashSet<String>,
    findings: Vec<(&'static str, String)>,
}

impl Scan {
    fn record(&mut self, id: &'static str, detail: impl Into<String>) {
        if self.collecting {
            return;
        }
        let ctx = self.context.last().map_or("<file>", String::as_str);
        self.findings
            .push((id, format!("{ctx}: {}", detail.into())));
    }

    fn attr_skips(attrs: &[Attribute]) -> bool {
        attrs.iter().any(|attr| match &attr.meta {
            Meta::Path(path) => matches!(path_tail(path).as_str(), "test" | "proof" | "proptest"),
            Meta::List(list) => {
                path_tail(&list.path) == "cfg" && list.tokens.to_string().contains("test")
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
        if last.ident != "HashMap" {
            return;
        }
        let PathArguments::AngleBracketed(args) = &last.arguments else {
            return;
        };
        if args.args.iter().any(|arg| {
            matches!(
                arg,
                GenericArgument::Type(Type::Path(inner)) if path_tail(&inner.path) == "String"
            )
        }) {
            self.record("no_hot_path_allocation", "HashMap<String, _> map");
        }
    }

    fn check_macro(&mut self, path: &Path) {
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
        self.check_push(call);
    }

    fn check_push(&mut self, call: &ExprMethodCall) {
        if self.hot
            && call.method == "push"
            && let Expr::Path(path) = &*call.receiver
            && let Some(seg) = path.path.segments.first()
            && path.path.segments.len() == 1
            && seg.arguments.is_none()
            && let name = seg.ident.to_string()
            && self.unreserved.contains(&name)
            && !self.reserved.contains(&name)
        {
            self.record(
                "no_hot_path_allocation",
                format!("`{name}.push` no reserve"),
            );
        }
    }

    fn collect_reserves(&mut self, block: &Block) {
        self.reserved.clear();
        self.unreserved.clear();
        self.collecting = true;
        self.visit_block(block);
        self.collecting = false;
    }
}

impl<'ast> Visit<'ast> for Scan {
    fn visit_local(&mut self, node: &'ast Local) {
        let pat = match &node.pat {
            Pat::Type(typed) => &*typed.pat,
            other => other,
        };
        if self.collecting
            && let Some(init) = &node.init
            && let Pat::Ident(bind) = pat
        {
            let name = bind.ident.to_string();
            if let Some((base, tail)) = call_tail(&init.expr) {
                if matches!(tail.as_str(), "with_capacity" | "reserve" | "reserve_exact") {
                    self.reserved.insert(name.clone());
                } else if matches!(base.as_str(), "Vec" | "String" | "Box") && tail == "new" {
                    self.unreserved.insert(name.clone());
                }
            }
            if matches!(&*init.expr, Expr::Macro(mac) if path_tail(&mac.mac.path) == "vec") {
                self.unreserved.insert(name);
            }
        } else if let Some(init) = &node.init {
            let ignored = matches!(pat, Pat::Wild(_))
                || matches!(pat, Pat::Ident(bind) if bind.ident.to_string().starts_with('_'));
            if ignored && matches!(init.expr.as_ref(), Expr::Call(_) | Expr::MethodCall(_)) {
                self.record("no_ignored_result", "discarded Result/Option binding");
            }
        }
        visit::visit_local(self, node);
    }

    fn visit_item(&mut self, node: &'ast Item) {
        match node {
            Item::Use(item) if !Self::attr_skips(&item.attrs) && self.runtime => {
                self.check_words(use_words(&item.tree).into_iter());
            }
            Item::Impl(item) if !Self::attr_skips(&item.attrs) && item.unsafety.is_some() => {
                self.record("no_unsafe_in_first_party", "unsafe impl block");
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
        if Self::attr_skips(&node.attrs) {
            return;
        }
        self.context.push(node.sig.ident.to_string());
        if self.hot {
            self.collect_reserves(&node.block);
        }
        visit::visit_item_fn(self, node);
        self.context.pop();
    }

    fn visit_impl_item(&mut self, node: &'ast ImplItem) {
        let ImplItem::Fn(item) = node else {
            visit::visit_impl_item(self, node);
            return;
        };
        if Self::attr_skips(&item.attrs) {
            return;
        }
        self.context.push(item.sig.ident.to_string());
        if self.hot {
            self.collect_reserves(&item.block);
        }
        visit::visit_impl_item(self, node);
        self.context.pop();
    }

    fn visit_expr(&mut self, node: &'ast Expr) {
        match node {
            Expr::Unsafe(_) => self.record("no_unsafe_in_first_party", "unsafe block"),
            Expr::Index(_) => self.record("no_unchecked_indexing", "indexing or slicing"),
            Expr::Cast(_) => self.record("no_unchecked_casts", "`as` cast"),
            Expr::MethodCall(call) => self.check_method_call(call),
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
