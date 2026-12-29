//! Compare syntax only. The production function inventory is never extended.
use super::super::super::{locations, scan};
use super::{TestResult, check, observed};
use syn::{ImplItemFn, parse_str};

#[test]
fn borrowed_alias_and_qualified_call_controls() -> TestResult {
    let method = parse_str(
        "fn write(&self) {
        let mut guard = self.state.try_write().unwrap();
        let entries = guard.rows.get_mut(i).unwrap();
        entries.pop_back();
        storage::commit_submission(batch);
        self.queue.enqueue_journaled(row);
        self.channel.acknowledge_ticket(ticket);
        self.queue.enqueueable();
        self.queue.iter().take(1);
        scratch.pop_back();
        self.state.read().unwrap().len();
    }",
    )?;
    let sites = observed(&method);
    check(sites.len() == 4, &format!("unexpected sites: {sites:?}"))?;
    for (site, name) in sites.iter().zip([
        "pop_back",
        "commit_submission",
        "enqueue_journaled",
        "acknowledge_ticket",
    ]) {
        check(site.contains(name), site)?;
    }
    Ok(())
}

#[test]
fn independent_nested_function_is_not_an_outer_effect() -> TestResult {
    let outer: ImplItemFn =
        parse_str("fn read(&self) { fn nested() { batch.commit(); } self.count() }")?;
    check(
        observed(&outer).is_empty(),
        "nested function assigned to outer",
    )
}

#[test]
fn deletion_in_real_quota_reservation_leaves_function_inventory_unchanged() -> TestResult {
    let file = "vb_runtime/quota.rs";
    let owner = "vb_runtime/quota.rs::SharedQuotaLedger::reserve";
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vb_runtime/src/quota.rs"
    ));
    let changed = source.replace("reserve_tenant_cost(&mut ledger, tenant, cost)?;", "");
    check(source != changed, "missing quota mutation anchor")?;
    let inspect = |text: &str| -> Result<_, Box<dyn std::error::Error>> {
        let parsed = syn::parse_file(text)?;
        let mut functions = Vec::new();
        scan::items(&mut functions, file, "", &parsed.items)?;
        let ids: Vec<_> = functions
            .iter()
            .filter(|f| f.mutator)
            .map(|f| f.id.clone())
            .collect();
        check(
            ids.iter().any(|id| id == owner),
            "production quota writer missing",
        )?;
        let indexed = locations::index(text, file)?;
        let lines = locations::original_lines(&indexed, &[owner])?;
        let mut sites = None;
        for item in parsed.items {
            if let syn::Item::Impl(block) = item {
                for member in block.items {
                    if let syn::ImplItem::Fn(method) = member
                        && lines.get(owner) == Some(&method.sig.fn_token.span.start().line)
                    {
                        sites = Some(observed(&method));
                    }
                }
            }
        }
        Ok((ids, sites.ok_or("quota method not resolved")?))
    };
    let (before, sites) = inspect(source)?;
    let (after, remaining) = inspect(&changed)?;
    check(before == after, "mutation must retain ordinary census")?;
    check(
        sites.len() == 3 && remaining.len() == 2,
        "tenant reservation not distinguished",
    )?;
    check(
        sites
            .first()
            .is_some_and(|s| s.contains("reserve_tenant_cost")),
        "wrong deleted site",
    )
}

#[test]
fn owned_builder_is_not_shared_state() -> TestResult {
    let builder = parse_str(
        "fn with_retry_limit(mut self, n: usize) -> Self { self.retry_limit = n; self }",
    )?;
    check(
        observed(&builder).is_empty(),
        "owned builder assigned shared write",
    )
}
