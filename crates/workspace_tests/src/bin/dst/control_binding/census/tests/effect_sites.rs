//! Experimental syntax observations only. No manifest assignments or execution credit.
use super::{TestResult, check};
use syn::{ImplItemFn, parse_str};

use quote::ToTokens;
use std::collections::BTreeSet;
use syn::visit::{self, Visit};
use syn::{BinOp, Expr, FnArg, Pat, Type};

// Lexical aliases only, not type inference or reachability. Preserve each
// occurrence, even when the same instruction appears twice in one method.
struct Sites {
    roots: BTreeSet<String>,
    events: Vec<String>,
}

fn observed(method: &ImplItemFn) -> Vec<String> {
    let mut sites = Sites {
        roots: BTreeSet::new(),
        events: Vec::new(),
    };
    for arg in &method.sig.inputs {
        match arg {
            FnArg::Receiver(_) => {
                sites.roots.insert("self".into());
            }
            FnArg::Typed(arg) if matches!(&*arg.ty, Type::Reference(_)) => {
                if let Pat::Ident(id) = &*arg.pat {
                    sites.roots.insert(id.ident.to_string());
                }
            }
            _ => {}
        }
    }
    sites.visit_block(&method.block);
    sites
        .events
        .into_iter()
        .enumerate()
        .map(|(index, event)| format!("{}::effect:{index}:{event}", method.sig.ident))
        .collect()
}

impl Sites {
    // Assigning to a binding itself changes the local, unlike a field,
    // indexed place or dereference reached through that binding.
    fn shared_place(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Paren(p) => self.shared_place(&p.expr),
            Expr::Path(_) => false,
            _ => self.shared(expr),
        }
    }

    fn shared(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Path(p) => p
                .path
                .get_ident()
                .is_some_and(|id| self.roots.contains(&id.to_string())),
            Expr::Field(f) => self.shared(&f.base),
            Expr::Index(i) => self.shared(&i.expr),
            Expr::Reference(r) => self.shared(&r.expr),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.shared(&u.expr),
            Expr::Paren(p) => self.shared(&p.expr),
            Expr::Try(t) => self.shared(&t.expr),
            Expr::MethodCall(m) => {
                matches!(
                    m.method.to_string().as_str(),
                    "lock" | "try_lock" | "write" | "unwrap" | "expect" | "map_err" | "as_mut"
                ) && self.shared(&m.receiver)
            }
            _ => false,
        }
    }
}

impl<'a> Visit<'a> for Sites {
    fn visit_block(&mut self, block: &'a syn::Block) {
        let outer = self.roots.clone();
        visit::visit_block(self, block);
        self.roots = outer;
    }

    fn visit_local(&mut self, local: &'a syn::Local) {
        visit::visit_local(self, local);
        let binding = match &local.pat {
            Pat::Type(typed) => typed.pat.as_ref(),
            pattern => pattern,
        };
        if let Pat::Ident(id) = binding {
            let name = id.ident.to_string();
            if local
                .init
                .as_ref()
                .is_some_and(|init| self.shared(&init.expr))
            {
                self.roots.insert(name);
            } else {
                self.roots.remove(&name);
            }
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        visit::visit_expr(self, expr);
        let effect = match expr {
            Expr::Assign(a) => self.shared_place(&a.left),
            Expr::Binary(b) => {
                matches!(
                    b.op,
                    BinOp::AddAssign(_)
                        | BinOp::SubAssign(_)
                        | BinOp::BitOrAssign(_)
                        | BinOp::MulAssign(_)
                        | BinOp::DivAssign(_)
                        | BinOp::RemAssign(_)
                        | BinOp::BitAndAssign(_)
                        | BinOp::BitXorAssign(_)
                        | BinOp::ShlAssign(_)
                        | BinOp::ShrAssign(_)
                ) && self.shared_place(&b.left)
            }
            Expr::MethodCall(m) => match m.method.to_string().as_str() {
                "commit" | "commit_locked" | "commit_synced" | "append_event" | "persist"
                | "send" | "try_send" | "enqueue" => true,
                "push" | "push_back" | "pop_front" | "drain" | "insert" | "remove" | "store"
                | "fetch_add" => self.shared(&m.receiver),
                _ => false,
            },
            _ => false,
        };
        if effect {
            self.events.push(expr.to_token_stream().to_string());
        }
    }
}

#[test]
fn queue_writer_and_read_only_lock_are_distinct() -> TestResult {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vb_storage/src/queue/writer.rs"
    ));
    let file = syn::parse_file(source)?;
    let mut methods = file
        .items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Impl(block) => Some(&block.items),
            _ => None,
        })
        .flatten()
        .filter_map(|item| match item {
            syn::ImplItem::Fn(method) => Some(method),
            _ => None,
        });
    let writer = methods
        .clone()
        .find(|m| m.sig.ident == "enqueue")
        .ok_or("missing enqueue")?;
    let reader = methods
        .find(|m| m.sig.ident == "pending_high_water_for_run")
        .ok_or("missing reader")?;
    let sites = observed(writer);
    check(
        sites.len() == 2,
        "expected pending byte update and queue insertion",
    )?;
    check(
        sites.first().is_some_and(|s| s.contains("pending_bytes")),
        "missing byte update",
    )?;
    check(
        sites.last().is_some_and(|s| s.contains("push_back")),
        "missing insertion",
    )?;
    check(observed(reader).is_empty(), "read-only lock counted")
}

#[test]
fn aliases_follow_guard_scope_not_shadowed_scratch() -> TestResult {
    let method = parse_str(
        "fn reserve(&self) {
        let mut guard = self.inner.lock().unwrap();
        let ledger = &mut *guard;
        ledger.usage = next;
        { let ledger = Scratch::new(); ledger.usage += cost; }
        ledger.global_usage += cost;
        let mut local = Vec::new(); local.push(item);
    }",
    )?;
    let sites = observed(&method);
    check(sites.len() == 2, "expected two ledger updates only")?;
    check(
        sites.last().is_some_and(|s| s.contains("global_usage")),
        "shadow escaped scope",
    )
}

#[test]
fn borrowed_queue_alias_is_not_a_local_counter() -> TestResult {
    let method = parse_str(
        "fn update(queue: &Queue) {
        let mut guard = queue.inner.write().unwrap();
        let mut count = guard.count;
        count += 1;
        let pending = &mut guard.pending;
        pending.push_back(count);
    }",
    )?;
    let sites = observed(&method);
    check(
        sites.len() == 1,
        "guard acquisition or local counter counted",
    )?;
    check(
        sites.first().is_some_and(|site| site.contains("push_back")),
        "alias write lost",
    )
}

#[test]
fn nested_guard_alias_distinguishes_removed_compound_write() -> TestResult {
    let source = "fn debit(&self) {
        let mut guard = self.inner.lock().unwrap();
        let ledger = &mut guard.ledger;
        {
            let totals: &mut Totals = &mut ledger.totals;
            totals.used += cost;
            { let totals: &mut Totals = &mut scratch; totals.local += cost; }
            totals.free -= cost;
        }
    }";
    let sites = observed(&parse_str(source)?);
    let removed = observed(&parse_str(&source.replace("totals.free -= cost;", ""))?);
    check(
        sites.len() == 2 && removed.len() == 1,
        "expected only ledger updates",
    )?;
    check(
        sites.first() == removed.first() && sites.first().is_some_and(|s| s.contains("used")),
        "unrelated debit changed",
    )?;
    check(
        sites.last().is_some_and(|s| s.contains("free")),
        "missing decrement",
    )
}

#[test]
fn same_method_addition_and_replacement_change_sites() -> TestResult {
    let sites = |tail: &str| -> syn::Result<Vec<String>> {
        let method = parse_str(&format!("fn flush(&self) {{ batch.commit(); {tail} }}"))?;
        Ok(observed(&method))
    };
    let before = sites("")?;
    let after = sites("batch.commit();")?;
    check(
        before.len() == 1 && after.len() == 2,
        "duplicate commit hidden",
    )?;
    check(
        after.first() == before.first() && after.first() != after.last(),
        "site ordinal lost",
    )?;
    check(
        after != sites("self.sender.try_send(item);")?,
        "same-count change hidden",
    )?;
    check(
        sites("self.sender.try_send(a);")? != sites("self.sender.try_send(b);")?,
        "argument change hidden",
    )
}
