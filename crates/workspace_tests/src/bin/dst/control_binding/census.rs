use super::source::{excluded, scan_lenient};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use syn::visit::Visit;
use syn::{Expr, FnArg, ImplItem, Item, Pat, Type};

const CRATES: [&str; 10] = [
    "vb_core",
    "vb_runtime",
    "vb_storage",
    "vb_ipc",
    "vb_http",
    "vb_compile",
    "vb_expr",
    "vb_yaml",
    "vb_validate",
    "velvet_ballistics",
];

pub(super) struct Function {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) mutator: bool,
}

fn mutating(sig: &syn::Signature) -> bool {
    sig.inputs.iter().any(|input| match input {
        FnArg::Receiver(receiver) => receiver.reference.is_some() && receiver.mutability.is_some(),
        FnArg::Typed(typed) => {
            matches!(&*typed.ty, Type::Reference(reference) if reference.mutability.is_some())
                && !matches!(&*typed.pat, Pat::Wild(_))
        }
    })
}

fn effect_operation(name: &str) -> bool {
    const OPERATIONS: &[&str] = &[
        "ack", "acknowledge", "append_event", "append_journaled", "append_strict", "commit",
        "enqueue", "flush_batch", "persist", "send", "sync", "try_send",
    ];
    OPERATIONS.iter().any(|operation| {
        name == *operation
            || name
                .strip_prefix(operation)
                .is_some_and(|suffix| suffix.starts_with('_'))
    })
}

fn effect_function(name: &str) -> bool {
    matches!(
        name,
        "append" | "commit_submission" | "reserve_tenant_cost" | "release_tenant_cost"
            | "store_compiled_artifact" | "store_workflow_artifacts"
    )
}

fn state_mutation(name: &str) -> bool {
    matches!(
        name,
        "and_modify" | "append" | "clear" | "delete" | "drain" | "extend" | "extend_from_slice"
            | "fetch_add" | "fetch_and" | "fetch_max" | "fetch_min" | "fetch_or" | "fetch_sub"
            | "fetch_update" | "fetch_xor" | "insert" | "or_default" | "or_insert" | "pop"
            | "pop_back" | "pop_front" | "push" | "push_back" | "push_front" | "remove"
            | "retain" | "resize" | "set" | "set_len" | "set_limits" | "sort" | "store"
            |         "swap" | "truncate" | "update" | "recv" | "recv_timeout" | "release" | "write"
            | "write_all" | "write_vectored" | "try_recv" | "dequeue" | "compare_exchange"
            | "compare_exchange_weak"
    )
}

#[derive(Default)]
struct LockFinder(BTreeSet<String>);

impl LockFinder {
    fn root(expression: &Expr) -> Option<String> {
        match expression {
            Expr::Path(path) => path.path.segments.first().map(|segment| segment.ident.to_string()),
            Expr::Field(field) => Self::root(&field.base),
            Expr::Index(index) => Self::root(&index.expr),
            Expr::Reference(reference) => Self::root(&reference.expr),
            Expr::Unary(unary) => Self::root(&unary.expr),
            Expr::MethodCall(call) => Self::root(&call.receiver),
            Expr::Paren(paren) => Self::root(&paren.expr),
            Expr::Group(group) => Self::root(&group.expr),
            Expr::Try(expression) => Self::root(&expression.expr),
            Expr::Cast(cast) => Self::root(&cast.expr),
            _ => None,
        }
    }
}

impl<'ast> Visit<'ast> for LockFinder {
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if matches!(call.method.to_string().as_str(), "lock" | "try_lock" | "read" | "try_read" | "write" | "try_write")
            && let Some(root) = Self::root(&call.receiver)
        {
            self.0.insert(root);
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

struct EffectSites {
    sites: Vec<String>,
    persistent_roots: BTreeSet<String>,
}

impl EffectSites {
    fn record_assignment(&mut self, left: &Expr) -> bool {
        if !self.persistent_root(left) {
            return false;
        }
        match left {
            Expr::Field(_) | Expr::Index(_) => true,
            Expr::Unary(unary) => matches!(unary.op, syn::UnOp::Deref(_)),
            _ => false,
        }
    }

    fn persistent_root(&self, expression: &Expr) -> bool {
        match expression {
            Expr::Path(path) => path.path.segments.first().is_some_and(|segment| {
                self.persistent_roots.contains(&segment.ident.to_string())
            }),
            Expr::Field(field) => self.persistent_root(&field.base),
            Expr::Index(index) => self.persistent_root(&index.expr),
            Expr::Reference(reference) => self.persistent_root(&reference.expr),
            Expr::Unary(unary) => self.persistent_root(&unary.expr),
            Expr::MethodCall(call) if persistent_wrapper(call.method.to_string().as_str()) => {
                self.persistent_root(&call.receiver)
            }
            Expr::Paren(paren) => self.persistent_root(&paren.expr),
            Expr::Group(group) => self.persistent_root(&group.expr),
            Expr::Try(expression) => self.persistent_root(&expression.expr),
            Expr::Cast(cast) => self.persistent_root(&cast.expr),
            _ => false,
        }
    }

    fn record(&mut self, kind: &str, expression: &impl quote::ToTokens) {
        self.sites.push(format!(
            "{:04}:{kind}:{}",
            self.sites.len() + 1,
            expression.to_token_stream()
        ));
    }
}

impl<'ast> Visit<'ast> for EffectSites {
    fn visit_local(&mut self, local: &'ast syn::Local) {
        if let Some(initializer) = &local.init {
            let mut finder = LockFinder::default();
            finder.visit_expr(&initializer.expr);
            if let Pat::Ident(binding) = &local.pat
                && is_guard(&initializer.expr)
                && finder.0.iter().any(|root| self.persistent_roots.contains(root))
            {
                self.persistent_roots.insert(binding.ident.to_string());
            }
        }
        syn::visit::visit_local(self, local);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let name = call.method.to_string();
        let persistent_mutation = state_mutation(&name) && self.persistent_root(&call.receiver);
        if persistent_mutation || effect_operation(&name) {
            self.record("method", call);
        }
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Expr::Path(path) = &*call.func
            && path
                .path
                .segments
                .last()
                .is_some_and(|segment| effect_function(&segment.ident.to_string()))
        {
            self.record("call", call);
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_expr_assign(&mut self, assignment: &'ast syn::ExprAssign) {
        if self.record_assignment(&assignment.left) {
            self.record("assign", &assignment.left);
        }
        syn::visit::visit_expr_assign(self, assignment);
    }

    fn visit_expr_binary(&mut self, expression: &'ast syn::ExprBinary) {
        if matches!(
            expression.op,
            syn::BinOp::AddAssign(_)
                | syn::BinOp::SubAssign(_)
                | syn::BinOp::MulAssign(_)
                | syn::BinOp::DivAssign(_)
                | syn::BinOp::RemAssign(_)
                | syn::BinOp::BitXorAssign(_)
                | syn::BinOp::BitAndAssign(_)
                | syn::BinOp::BitOrAssign(_)
                | syn::BinOp::ShlAssign(_)
                | syn::BinOp::ShrAssign(_)
        ) && self.record_assignment(&expression.left)
        {
            self.record("compound-assign", &expression.left);
        }
        syn::visit::visit_expr_binary(self, expression);
    }
}

fn persistent_wrapper(name: &str) -> bool {
    matches!(
        name,
        "as_mut" | "borrow_mut" | "expect" | "get_mut" | "lock" | "map_err"
            | "read" | "try_borrow_mut" | "try_lock" | "try_read" | "try_write"
            | "unwrap" | "unwrap_or_else" | "write"
    )
}

fn is_guard(expression: &Expr) -> bool {
    match expression {
        Expr::MethodCall(call) => match call.method.to_string().as_str() {
            "lock" | "try_lock" | "write" | "try_write" | "read" | "try_read" => true,
            name if matches!(name, "expect" | "map_err" | "unwrap" | "unwrap_or_else") => {
                is_guard(&call.receiver)
            }
            _ => false,
        },
        Expr::Try(expression) => is_guard(&expression.expr),
        Expr::Unary(unary) => is_guard(&unary.expr),
        Expr::Paren(paren) => is_guard(&paren.expr),
        Expr::Group(group) => is_guard(&group.expr),
        _ => false,
    }
}

fn effect_sites(sig: &syn::Signature, body: &syn::Block) -> Vec<String> {
    let mut persistent_roots = BTreeSet::new();
    if sig.receiver().is_some_and(|receiver| receiver.reference.is_some()) {
        persistent_roots.insert("self".to_owned());
    }
    for input in &sig.inputs {
        if let FnArg::Typed(typed) = input
            && let Pat::Ident(binding) = &*typed.pat
            && (matches!(&*typed.ty, Type::Reference(_))
                || binding.ident == "shard"
                || binding.ident == "journal"
                || binding.ident == "sender")
        {
            persistent_roots.insert(binding.ident.to_string());
        }
    }
    let mut visitor = EffectSites {
        sites: Vec::new(),
        persistent_roots,
    };
    visitor.visit_block(body);
    visitor.sites
}


fn record(
    functions: &mut Vec<Function>,
    prefix: &str,
    owner: &str,
    attrs: &[syn::Attribute],
    sig: &syn::Signature,
    body: Option<&syn::Block>,
) {
    if excluded(attrs) || attrs.iter().any(|attr| attr.path().is_ident("test")) {
        return;
    }
    let name = sig.ident.to_string();
    let id = format!("{prefix}::{owner}{name}");
    if mutating(sig) {
        functions.push(Function {
            id: id.clone(),
            name: name.clone(),
            mutator: true,
        });
    }
    if let Some(body) = body {
        for site in effect_sites(sig, body) {
            functions.push(Function {
                id: format!("{id}::effect:{site}"),
                name: name.clone(),
                mutator: true,
            });
        }
    }
}

fn macro_mutates(mac: &syn::Macro) -> bool {
    mac.tokens
        .to_string()
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .any(|word| word == "mut")
}

fn refuse_macro(prefix: &str, attrs: &[syn::Attribute], mac: &syn::Macro) -> Result<(), String> {
    if excluded(attrs) || !macro_mutates(mac) {
        return Ok(());
    }
    Err(format!(
        "census cannot see through macro {}! in {prefix} that mentions mut",
        quote::ToTokens::to_token_stream(&mac.path)
    ))
}

fn items(
    functions: &mut Vec<Function>,
    prefix: &str,
    scope: &str,
    list: &[Item],
) -> Result<(), String> {
    for item in list {
        match item {
            Item::Fn(item) => record(
                functions,
                prefix,
                scope,
                &item.attrs,
                &item.sig,
                Some(&item.block),
            ),
            Item::Impl(item) if !excluded(&item.attrs) => {
                let owner = format!(
                    "{scope}{}::",
                    quote::ToTokens::to_token_stream(&item.self_ty)
                );
                for member in &item.items {
                    match member {
                        ImplItem::Fn(method) => {
                            record(
                                functions,
                                prefix,
                                &owner,
                                &method.attrs,
                                &method.sig,
                                Some(&method.block),
                            );
                        }
                        ImplItem::Macro(mac) => refuse_macro(prefix, &mac.attrs, &mac.mac)?,
                        _ => {}
                    }
                }
            }
            Item::Trait(item) if !excluded(&item.attrs) => {
                let owner = format!("{scope}{}::", item.ident);
                for member in &item.items {
                    match member {
                        syn::TraitItem::Fn(method) if method.default.is_some() => {
                            record(
                                functions,
                                prefix,
                                &owner,
                                &method.attrs,
                                &method.sig,
                                method.default.as_ref(),
                            );
                        }
                        syn::TraitItem::Macro(mac) => refuse_macro(prefix, &mac.attrs, &mac.mac)?,
                        _ => {}
                    }
                }
            }
            Item::Mod(m) if !excluded(&m.attrs) => {
                if let Some((_, children)) = &m.content {
                    let inner = format!("{scope}{}::", m.ident);
                    items(functions, prefix, &inner, children)?;
                }
            }
            Item::Macro(item) => refuse_macro(prefix, &item.attrs, &item.mac)?,
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn functions(root: &Path) -> Result<Vec<Function>, String> {
    let mut found = Vec::new();
    for name in CRATES {
        let base = root.join("crates").join(name).join("src");
        let mut seen = BTreeSet::new();
        for entry in ["lib.rs", "main.rs"] {
            if !base.join(entry).is_file() {
                continue;
            }
            scan_lenient(
                &base,
                entry,
                &mut |path: &std::path::Path, list: &[Item]| {
                    if !seen.insert(path.to_path_buf()) {
                        return Ok(());
                    }
                    let relative = path.strip_prefix(&base).map_err(|e| e.to_string())?;
                    let prefix = format!("{name}/{}", relative.display());
                    items(&mut found, &prefix, "", list)
                },
            )?;
        }
    }
    Ok(found)
}

pub(super) struct Row {
    pub(super) key: String,
    pub(super) bound: bool,
    pub(super) unbound: bool,
    pub(super) tla: String,
    pub(super) test: String,
    pub(super) reason: String,
    pub(super) count: usize,
    pub(super) digest: String,
}

pub(super) struct Binding {
    pub(super) source_id: String,
    pub(super) census_key: String,
    pub(super) model: String,
    pub(super) verification: String,
}

pub(super) fn parse(text: &str) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    let mut keys = BTreeSet::new();
    for (number, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [key, class, tla, test, reason, count, digest] = fields[..] else {
            return Err(format!("census row {} needs seven fields", number + 1));
        };
        let (bound, unbound) = match class {
            "bound" => (true, false),
            "unbound" => (false, true),
            "excluded" => (false, false),
            other => return Err(format!("census row {key} has unknown class {other}")),
        };
        if !keys.insert(key.to_owned()) {
            return Err(format!("census row {key} is repeated"));
        }
        rows.push(Row {
            key: key.to_owned(),
            bound,
            unbound,
            tla: tla.to_owned(),
            test: test.to_owned(),
            reason: reason.to_owned(),
            count: count
                .parse()
                .map_err(|_| format!("census row {key} has a bad count"))?,
            digest: digest.to_owned(),
        });
    }
    Ok(rows)
}

pub(super) fn validate(root: &Path, rows: &[Row], required: &str) -> Result<(), String> {
    for row in rows {
        if row.bound {
            let known = ["specs/tla", "specs"]
                .iter()
                .any(|dir| root.join(dir).join(format!("{}.tla", row.tla)).is_file());
            if !known {
                return Err(format!(
                    "census row {} names unknown model {}",
                    row.key, row.tla
                ));
            }
            if !required.lines().any(|name| name == row.test) {
                return Err(format!(
                    "census row {} names {} which is not a required replay",
                    row.key, row.test
                ));
            }
        } else if row.reason == "-" || row.reason.is_empty() || row.tla != "-" || row.test != "-" {
            let kind = if row.unbound { "unbound census row" } else { "census exclusion" };
            return Err(format!("{kind} {} needs only a reason", row.key));
        }
    }
    Ok(())
}

fn covers(key: &str, id: &str, name: &str) -> bool {
    if let Some(named) = key.strip_prefix("name:") {
        named == name
    } else if key.ends_with(".rs") {
        id.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with("::"))
    } else {
        id.starts_with(key)
    }
}

pub(super) fn assign<'a>(
    rows: &[Row],
    ids: &'a [(String, String)],
) -> Result<Vec<Vec<&'a str>>, String> {
    let mut assigned: Vec<Vec<&str>> = vec![Vec::new(); rows.len()];
    let mut unbound = Vec::new();
    for (id, name) in ids {
        let named = rows
            .iter()
            .position(|row| row.key.starts_with("name:") && covers(&row.key, id, name));
        let owner = named.or_else(|| {
            rows.iter()
                .enumerate()
                .filter(|(_, row)| !row.key.starts_with("name:") && covers(&row.key, id, name))
                .max_by_key(|(_, row)| row.key.len())
                .map(|(index, _)| index)
        });
        match owner {
            Some(index) => assigned[index].push(id),
            None => unbound.push(id.as_str()),
        }
    }
    if unbound.is_empty() {
        Ok(assigned)
    } else {
        Err(format!(
            "{} production state mutators have no census binding; first: {}",
            unbound.len(),
            unbound
                .iter()
                .copied()
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

pub(super) fn fingerprint(ids: &[&str]) -> String {
    let mut hash = blake3::Hasher::new();
    for id in ids {
        hash.update(id.as_bytes()).update(&[0]);
    }
    hash.finalize().to_hex()[..16].to_owned()
}

pub(super) fn verify(rows: &[Row], assigned: &[Vec<&str>]) -> Result<(), String> {
    for (row, ids) in rows.iter().zip(assigned) {
        if ids.is_empty() {
            return Err(format!(
                "census row {} matches no production mutator",
                row.key
            ));
        }
        if ids.len() != row.count || fingerprint(ids) != row.digest {
            return Err(format!(
                "census row {} drifted: manifest has {} mutators {}, production has {} mutators {}",
                row.key,
                row.count,
                row.digest,
                ids.len(),
                fingerprint(ids)
            ));
        }
    }
    Ok(())
}

pub(super) fn mutators(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut ids: Vec<(String, String)> = functions(root)?
        .into_iter()
        .filter(|function| function.mutator)
        .map(|function| (function.id, function.name))
        .collect();
    ids.sort();
    let mut seen: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (id, _) in &mut ids {
        let count = seen.entry(id.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            id.push_str(&format!("#{count}"));
        }
    }
    Ok(ids)
}

pub(super) fn render(rows: &[Row], assigned: &[Vec<&str>]) -> String {
    let mut text = String::new();
    for (row, ids) in rows.iter().zip(assigned) {
        let (class, tla, test, reason) = if row.bound {
            ("bound", row.tla.as_str(), row.test.as_str(), "-")
        } else if row.unbound {
            ("unbound", "-", "-", row.reason.as_str())
        } else {
            ("excluded", "-", "-", row.reason.as_str())
        };
        text.push_str(&format!(
            "{}\t{class}\t{tla}\t{test}\t{reason}\t{}\t{}\n",
            row.key,
            ids.len(),
            fingerprint(ids)
        ));
    }
    text
}

pub(super) fn bindings(root: &Path) -> Result<Vec<Binding>, String> {
    let rows = parse(include_str!("../census.tsv"))?;
    validate(root, &rows, include_str!("../required.txt"))?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    verify(&rows, &assigned)?;
    if let Some(row) = rows.iter().find(|row| row.unbound) {
        return Err(format!(
            "census row {} is not bound to a model and required replay: {}",
            row.key, row.reason
        ));
    }
    let names: BTreeMap<&str, &str> = ids
        .iter()
        .map(|(id, name)| (id.as_str(), name.as_str()))
        .collect();
    let mut bindings = Vec::new();
    for (row, row_ids) in rows.iter().zip(assigned) {
        if !row.bound {
            continue;
        }
        for source_id in row_ids {
            if !names.contains_key(source_id) {
                return Err(format!("census row {} assigned unknown mutator {source_id}", row.key));
            }
            bindings.push(Binding {
                source_id: source_id.to_owned(),
                census_key: row.key.clone(),
                model: row.tla.clone(),
                verification: row.test.clone(),
            });
        }
    }
    Ok(bindings)
}

pub(super) fn sync(root: &Path) -> Result<String, String> {
    let rows = parse(include_str!("../census.tsv"))?;
    validate(root, &rows, include_str!("../required.txt"))?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    Ok(render(&rows, &assigned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_refusal_pins_mut_detection() {
        let with_mut: syn::Macro = syn::parse_str("m!(fn f(x: &mut u8) {})").expect("macro");
        assert!(refuse_macro("p", &[], &with_mut).is_err());
        let without_mut: syn::Macro = syn::parse_str("m!(fn f(x: &u8) {})").expect("macro");
        assert!(refuse_macro("p", &[], &without_mut).is_ok());
        let mutate_word: syn::Macro = syn::parse_str("m!(fn mutate(x: &u8) {})").expect("macro");
        assert!(refuse_macro("p", &[], &mutate_word).is_ok());
    }

    fn ids(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
            .collect()
    }

    fn rows(text: &str) -> Vec<Row> {
        parse(text).expect("rows")
    }

    #[test]
    fn production_mutator_without_a_row_fails_closed() {
        let rows = rows("a/\tbound\tDriveBudget\tt\t-\t1\t-\n");
        let ids = ids(&[("a/x.rs::f", "f"), ("b/y.rs::g", "g")]);
        let error = assign(&rows, &ids).expect_err("unbound");
        assert!(error.contains("b/y.rs::g"), "{error}");
        assert!(!error.contains("a/x.rs::f"), "{error}");
    }

    #[test]
    fn named_rows_beat_paths_and_longest_path_beats_shorter() {
        let rows = rows(
            "a/\tbound\tM\tt\t-\t0\t-\na/deep/\tbound\tM\tt\t-\t0\t-\nname:fmt\texcluded\t-\t-\tr\t0\t-\n",
        );
        let ids = ids(&[
            ("a/deep/x.rs::T::fmt", "fmt"),
            ("a/deep/x.rs::run", "run"),
            ("a/y.rs::run", "run"),
        ]);
        let assigned = assign(&rows, &ids).expect("assigned");
        assert_eq!(assigned[0], ["a/y.rs::run"]);
        assert_eq!(assigned[1], ["a/deep/x.rs::run"]);
        assert_eq!(assigned[2], ["a/deep/x.rs::T::fmt"]);
    }

    #[test]
    fn file_rows_do_not_cover_sibling_files_with_the_same_prefix() {
        let rows = rows("a/x.rs\tbound\tM\tt\t-\t0\t-\n");
        let ids = ids(&[
            ("a/x.rs::f", "f"),
            ("a/x.rs.bak::f", "f"),
            ("a/xy.rs::f", "f"),
        ]);
        let error = assign(&rows, &ids).expect_err("siblings are unbound");
        assert!(error.starts_with("2 production state mutators"), "{error}");
    }

    #[test]
    fn added_removed_or_renamed_mutators_change_the_fingerprint() {
        let original = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
        assert_ne!(original, fingerprint(&["a/x.rs::f"]));
        assert_ne!(original, fingerprint(&["a/x.rs::f", "a/x.rs::h"]));
        assert_ne!(
            original,
            fingerprint(&["a/x.rs::f", "a/x.rs::g", "a/x.rs::i"])
        );
        assert_eq!(original, fingerprint(&["a/x.rs::f", "a/x.rs::g"]));
    }

    #[test]
    fn manifest_drift_and_stale_rows_are_rejected() {
        let ids = ids(&[("a/x.rs::f", "f"), ("a/x.rs::g", "g")]);
        let current = fingerprint(&["a/x.rs::f", "a/x.rs::g"]);
        let exact = rows(&format!("a/\tbound\tM\tt\t-\t2\t{current}\n"));
        let assigned = assign(&exact, &ids).expect("assigned");
        verify(&exact, &assigned).expect("exact");

        let grown = rows(&format!("a/\tbound\tM\tt\t-\t1\t{current}\n"));
        let assigned = assign(&grown, &ids).expect("assigned");
        assert!(
            verify(&grown, &assigned)
                .expect_err("count")
                .contains("drifted")
        );

        let swapped = rows("a/\tbound\tM\tt\t-\t2\t0000000000000000\n");
        let assigned = assign(&swapped, &ids).expect("assigned");
        assert!(verify(&swapped, &assigned).is_err());

        let stale = rows(&format!(
            "a/\tbound\tM\tt\t-\t2\t{current}\nz/\tbound\tM\tt\t-\t0\t{}\n",
            fingerprint(&[])
        ));
        let assigned = assign(&stale, &ids).expect("assigned");
        assert!(
            verify(&stale, &assigned)
                .expect_err("stale")
                .contains("matches no production")
        );
    }

    #[test]
    fn rows_must_name_a_real_model_and_a_required_replay() {
        let root = crate::runner::root();
        let known = rows("a/\tbound\tDriveBudget\treplay\t-\t1\t-\n");
        validate(root, &known, "replay\n").expect("valid");
        let missing_test = validate(root, &known, "other\n").expect_err("test");
        assert!(
            missing_test.contains("not a required replay"),
            "{missing_test}"
        );
        let ghost = rows("a/\tbound\tNoSuchModel\treplay\t-\t1\t-\n");
        assert!(
            validate(root, &ghost, "replay\n")
                .expect_err("model")
                .contains("unknown model")
        );
        let unexplained = rows("a/\texcluded\t-\t-\t-\t1\t-\n");
        assert!(validate(root, &unexplained, "").is_err());
        let hybrid = rows("a/\texcluded\tDriveBudget\t-\treason\t1\t-\n");
        assert!(validate(root, &hybrid, "").is_err());
        let unbound = rows("a/\tunbound\t-\t-\tmissing replay\t1\t-\n");
        validate(root, &unbound, "").expect("explicit missing-family row");
        assert!(bindings(root).is_err(), "unbound rows keep the shipping gate closed");
    }

    #[test]
    fn effect_sites_catch_interior_writes_and_durable_calls() {
        fn sites(source: &str) -> Vec<String> {
            let function: syn::ItemFn = syn::parse_str(source).expect("function");
            effect_sites(&function.sig, &function.block)
        }

        let dropped = sites("fn send(&self, sender: &Sender) { sender.send(msg); }");
        assert_eq!(dropped.len(), 1, "acknowledgement writes through borrowed persistent handles");
        let mutation_through_reference = sites("fn enqueue(queue: &Queue) { queue.enqueue(item); }");
        assert_eq!(mutation_through_reference.len(), 1, "interior writes through shared borrows are counted");
        let baseline = sites(
            "fn enqueue(&self, item: Ticket) { let mut inner = self.inner.lock().unwrap(); inner.items.push_back(item); }",
        );
        assert_eq!(baseline.len(), 1, "queue push is an independent effect site");
        assert!(baseline.iter().any(|site| site.contains("push_back")));

        let added = sites(
            "fn enqueue(&self, item: Ticket) { let mut inner = self.inner.lock().unwrap(); inner.items.push_back(item); self.sender.try_send(item); }",
        );
        assert_eq!(added.len(), 2, "added acknowledgement/send site changes census");
        assert_ne!(baseline, added, "added try_send changes the census sites");

        let quota = sites(
            "fn reserve(&self) { let mut ledger = self.inner.lock().unwrap(); ledger.usage = next; ledger.global_usage += cost; }",
        );
        assert_eq!(quota.len(), 2, "field update and compound debit are seen");
        assert!(quota.iter().any(|site| site.contains("ledger . usage")));
        assert!(quota.iter().any(|site| site.contains("ledger . global_usage")));

        let append = sites(
            "fn append(&self) { batch.append_event(event); batch.strict().commit_locked(&guard); }",
        );
        assert_eq!(append.len(), 2, "append and durable commit are represented");
        assert!(append.iter().any(|site| site.contains("append_event")));
        assert!(append.iter().any(|site| site.contains("commit_locked")));

        let pure = sites("fn inspect(&self) -> usize { self.inner.len() }");
        let borrowed_read = sites("fn inspect(queue: &Queue) -> usize { queue.len() }");
        assert!(borrowed_read.is_empty(), "shared read-only borrows do not create effect sites");
        let bounded_read = sites("fn inspect(headers: &Headers) -> usize { headers.iter().take(10).count() }");
        assert!(bounded_read.is_empty(), "bounded reads remain outside the mutation census");
        assert!(pure.is_empty(), "ordinary reads do not enter the mutation census");
        let lock_only = sites("fn len(&self) -> usize { self.inner.lock().unwrap().items.len() }");
        assert!(lock_only.is_empty(), "locking solely to read is not a mutation");
        let write_lock_only = sites("fn read(&self) { let _guard = self.inner.write(); }");
        assert!(write_lock_only.is_empty(), "acquiring a write guard is not a mutation");
    }

    #[test]
    fn discovered_effect_ids_bind_to_their_source_family() {
        fn discover(source: &str) -> Vec<String> {
            let function: syn::ItemFn = syn::parse_str(source).expect("function");
            let mut discovered = Vec::new();
            if mutating(&function.sig) {
                discovered.push(function.sig.ident.to_string());
            }
            discovered.extend(effect_sites(&function.sig, &function.block).into_iter().map(|site| {
                format!("{}::effect:{site}", function.sig.ident)
            }));
            discovered
        }

        let before = discover(
            "fn flush(&self) { batch.commit(); state.pending.drain(..1); }",
        );
        let after = discover(
            "fn flush(&self) { batch.commit(); state.pending.drain(..1); state.pending.pop_front(); }",
        );
        assert_eq!(before.len(), 2);
        assert_eq!(after.len(), 3);
        assert!(after.iter().all(|id| id.starts_with("flush::")));
        assert_ne!(fingerprint(&before.iter().map(String::as_str).collect::<Vec<_>>()),
            fingerprint(&after.iter().map(String::as_str).collect::<Vec<_>>()));
    }

    fn added_effect_site_cannot_hide_inside_an_existing_function() {
        let parse = |source: &str| -> syn::ItemFn {
            syn::parse_str(source).expect("function")
        };
        let before = parse(
            "fn flush(&self) { let mut state = state.lock().unwrap(); batch.commit(); state.pending.drain(..1); }",
        );
        let after = parse(
            "fn flush(&self) { let mut state = state.lock().unwrap(); batch.commit(); state.pending.drain(..1); state.pending.pop_front(); }",
        );
        assert_eq!(effect_sites(&before.sig, &before.block).len(), 2);
        assert_eq!(effect_sites(&after.sig, &after.block).len(), 3);
    }

    #[test]
    fn mutating_signatures_include_receivers_and_named_mutable_borrows() {
        let parse = |source: &str| -> bool {
            let item: syn::ItemFn = syn::parse_str(source).expect("fn");
            mutating(&item.sig)
        };
        assert!(parse("fn f(state: &mut State) {}"));
        assert!(!parse("fn f(state: &State) {}"));
        assert!(!parse("fn f(state: State) {}"));
        assert!(!parse("fn f(_: &mut State) {}"));
        let method: syn::ImplItemFn = syn::parse_str("fn f(&mut self) {}").expect("method");
        assert!(mutating(&method.sig));
        let shared: syn::ImplItemFn = syn::parse_str("fn f(&self) {}").expect("method");
        assert!(!mutating(&shared.sig));
    }
}
