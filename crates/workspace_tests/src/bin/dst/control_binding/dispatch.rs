use super::{parse_source, require_include};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use syn::{Expr, ImplItem, Item, Type};

mod arms;
mod handlers;
mod payload;
mod settlement;
mod turn;

type Cases = BTreeMap<String, Vec<String>>;
type Tree = BTreeMap<String, Cases>;

pub(super) fn graph(root: &Path, commands: &[String]) -> Result<BTreeSet<String>, String> {
    let module = parse_source(root, "crates/vb_runtime/src/shard/impl_.rs")?;
    let mut tree = Tree::new();
    let mut payloads = payload::Bindings::new(root, &module)?;
    for name in [
        "dispatch",
        "dispatch_submit",
        "dispatch_gates",
        "dispatch_control",
        "dispatch_delivery",
    ] {
        let relative = format!("impl_parts/chunk_001/{name}.rs");
        require_include(&module, &relative)?;
        let file = parse_source(root, &format!("crates/vb_runtime/src/shard/{relative}"))?;
        for item in &file.items {
            let Item::Impl(block) = item else { continue };
            if block.trait_.is_some()
                || !block.attrs.is_empty()
                || !matches!(&*block.self_ty, Type::Path(p) if p.path.is_ident("Shard"))
            {
                return Err(format!("unexpected dispatch implementation in {relative}"));
            }
            for item in &block.items {
                let ImplItem::Fn(method) = item else { continue };
                let name = method.sig.ident.to_string();
                if !name.starts_with("dispatch_") {
                    continue;
                }
                let cases = arms::cases(&file, method, &name)?;
                payloads.record(method)?;
                if tree.insert(name.clone(), cases).is_some() {
                    return Err(format!("duplicate Shard::{name}"));
                }
            }
        }
    }
    let chunk = "crates/vb_runtime/src/shard/impl_parts/chunk_001";
    settlement::check(
        &parse_source(root, &format!("{chunk}/dispatch_delivery.rs"))?,
        &parse_source(root, &format!("{chunk}/dispatch_gates.rs"))?,
    )?;
    let path = root.join("crates/vb_runtime/tests/fixtures/shard_dispatch.tsv");
    let fixture = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut routes = routes(tree, commands)?;
    if payloads.rows.len() != commands.len() {
        return Err("missing command payload binding".into());
    }
    let graph = handlers::bind(root, &mut routes)?;
    routes.extend(payloads.rows);
    compare(&fixture, &routes)?;
    let (_, rest) = fixture.split_once('\n').ok_or("empty dispatch inventory")?;
    arms::reject_wrong_branches()?;
    let reversed = fixture.replacen(
        "require_pending_action_ownership\thandle_action_completion",
        "handle_action_completion\trequire_pending_action_ownership",
        1,
    );
    let remapped = fixture.replacen("MapMissingRun", "Propagate", 1);
    let misrouted = fixture.replacen(
        "run__generation__deadline__kind",
        "run__deadline__generation__kind",
        1,
    );
    let premature = fixture.replacen(
        "take_run_state__try__drive_resolved_timer",
        "drive_resolved_timer__take_run_state__try",
        1,
    );
    let budget = fixture.replacen("if__var_budget_exceeded", "if__unsupported", 1);
    let receipt = fixture.replacen("var_context__field_output__or", "var_output__or", 1);
    let unsettled = fixture.replacen("\tStop\tError\t", "\tStop\tDone\t", 1);
    for (label, row) in [
        ("first route removed", rest),
        ("delivery before ownership", &reversed),
        ("missing run not mapped", &remapped),
        ("timer fields exchanged", &misrouted),
        ("timer driven before its run is taken", &premature),
        ("budget guard changed", &budget),
        ("receipt compared with itself", &receipt),
        ("failed delivery reported as done", &unsettled),
    ] {
        if compare(row, &routes).is_ok() {
            return Err(format!(
                "altered command delivery escaped detection: {label}"
            ));
        }
    }
    Ok(graph)
}

pub(super) fn check(root: &Path, commands: &[String]) -> Result<(), String> {
    let graph = graph(root, commands)?;
    let path = root.join("crates/vb_runtime/tests/fixtures/shard_handlers.tsv");
    let fixture = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rows = fixture.lines();
    for expected in &graph {
        if rows.next() != Some(expected.as_str()) {
            let key = expected
                .rsplit_once('\t')
                .map_or(expected.as_str(), |(id, _)| id);
            return Err(format!(
                "unbound handler change at {key}; review cargo dst handler-graph"
            ));
        }
    }
    if rows.next().is_some() {
        return Err("obsolete handler binding".into());
    }
    Ok(())
}

fn compare(fixture: &str, expected: &BTreeSet<String>) -> Result<(), String> {
    let mut rows = fixture.lines();
    for route in expected {
        let row = rows.next();
        if row != Some(route.as_str()) {
            return Err(format!(
                "ShardCommand route mismatch: production {route:?}, TLC {row:?}"
            ));
        }
    }
    if let Some(row) = rows.next() {
        return Err(format!("unbound TLC route {row:?}"));
    }
    Ok(())
}

fn routes(mut tree: Tree, commands: &[String]) -> Result<BTreeSet<String>, String> {
    let mut rows = BTreeSet::new();
    for command in commands {
        let group = single(take(&mut tree, "dispatch_command", command)?)?;
        let calls = take(&mut tree, &group, command)?;
        let (via, leaf) = match calls.as_slice() {
            [helper] if helper.starts_with("dispatch_") => {
                let leaf = take(&mut tree, helper, command)?;
                (helper.as_str(), leaf)
            }
            _ => ("Direct", calls),
        };
        let (first, second) = match leaf.as_slice() {
            [one] => (one.as_str(), "None"),
            [one, two] => (one.as_str(), two.as_str()),
            _ => {
                return Err(format!(
                    "unsupported ShardCommand::{command} route {leaf:?}"
                ));
            }
        };
        rows.insert(format!(
            "ShardDispatch\t{command}\t{group}\t{via}\t{first}\t{second}"
        ));
        if second != "None" {
            let outcomes = match first {
                "settle_delivery" | "deliver_bound_gate_decision" => vec![
                    ("Applied", "Done"),
                    ("Refused", "Done"),
                    ("RunEnded", "Done"),
                    ("Stop", "Error"),
                ],
                "require_pending_action_ownership" => vec![
                    ("Owned", second),
                    ("Refused", "Done"),
                    ("OwnershipError", "Error"),
                ],
                "handle_resume" => vec![
                    ("AlreadyRunning", second),
                    ("Resumed", "Done"),
                    ("ResumeError", "Error"),
                ],
                _ => return Err(format!("unmodeled guard {first}")),
            };
            for (decision, target) in outcomes {
                rows.insert(format!(
                    "ShardBranch\t{command}\t{first}\t{decision}\t{target}\t{second}"
                ));
            }
        }
    }
    if let Some((name, cases)) = tree.iter().find(|(_, cases)| !cases.is_empty()) {
        return Err(format!("unreachable dispatch arms in {name}: {cases:?}"));
    }
    Ok(rows)
}

fn single(mut calls: Vec<String>) -> Result<String, String> {
    if calls.len() != 1 {
        return Err(format!("ambiguous command group: {calls:?}"));
    }
    calls.pop().ok_or_else(|| "missing dispatch group".into())
}

fn take(tree: &mut Tree, method: &str, command: &str) -> Result<Vec<String>, String> {
    tree.get_mut(method)
        .and_then(|cases| cases.remove(command))
        .ok_or_else(|| format!("{method} has no binding for ShardCommand::{command}"))
}

fn named(expr: &Expr, name: &str) -> bool {
    matches!(expr, Expr::Path(p) if p.path.is_ident(name))
}
