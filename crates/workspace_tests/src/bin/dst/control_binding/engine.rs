use super::{enum_variants, parse_source, source};
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use syn::{Expr, Item, Pat, Stmt};

const KINDS: &str = "crates/vb_core/src/workflow/node_kind.rs";
const FIXTURES: &str = "crates/vb_runtime/tests/fixtures";

pub(crate) const REPLAYS: &[&str] = &[
    "engine::drive::tests::scalar_drive::scalar_drive_replays_tlc_edges",
    "engine::drive::tests::suspend_drive::suspend_drive_replays_tlc_edges",
    "engine::drive::tests::loop_drive::loop_drive_replays_tlc_edges",
    "engine::drive::tests::parallel_drive::parallel_drive_replays_tlc_edges",
    "engine::drive::tests::collect_drive::collect_drive_replays_tlc_edges",
];

pub(super) fn check(root: &Path) -> Result<(), String> {
    let graph = graph(root)?;
    let expected = std::fs::read_to_string(root.join(FIXTURES).join("engine_dispatch.tsv"))
        .map_err(|error| format!("engine dispatch: {error}"))?;
    compare(&graph, expected.lines())?;
    let prefix = "EngineDispatch\tSetConst\t";
    let removed = expected.lines().filter(|line| !line.starts_with(prefix));
    match compare(&graph, removed) {
        Err(error) if error.starts_with(&format!("unbound engine transition: {prefix}")) => Ok(()),
        result => Err(format!("missing SetConst binding not detected: {result:?}")),
    }
}

fn compare<'a>(
    graph: &BTreeSet<String>,
    mut rows: impl Iterator<Item = &'a str>,
) -> Result<(), String> {
    for entry in graph {
        let previous = rows.next();
        if previous != Some(entry.as_str()) {
            return Err(format!(
                "unbound engine transition: {entry}, expected {previous:?}"
            ));
        }
    }
    if let Some(row) = rows.next() {
        return Err(format!("orphan engine binding: {row}"));
    }
    Ok(())
}

pub(super) fn graph(root: &Path) -> Result<BTreeSet<String>, String> {
    let kinds = enum_variants(
        &parse_source(root, KINDS)?,
        "CompiledNodeKind",
        &root.join(KINDS),
    )?;
    let mut rows = BTreeSet::new();
    let mut routes = production(root, &mut rows)?;
    let mut cases = BTreeSet::new();
    for &replay in REPLAYS {
        if !include_str!("../required.txt")
            .lines()
            .any(|name| name == replay)
        {
            return Err(format!("engine replay not required: {replay}"));
        }
        let name = replay
            .rsplit_once("::")
            .and_then(|(_, test)| test.strip_suffix("_replays_tlc_edges"))
            .ok_or("invalid drive replay name")?;
        let fixture = root.join(FIXTURES).join(format!("{name}.txt"));
        let text =
            std::fs::read_to_string(&fixture).map_err(|e| format!("{}: {e}", fixture.display()))?;
        let mut identities = BTreeSet::new();
        let mut prev = None;
        for row in text.lines() {
            let (kind, edge) = row
                .split_once('|')
                .ok_or_else(|| format!("bad {name} edge: {row}"))?;
            if edge.is_empty() || prev.is_some_and(|last| last >= row) {
                return Err(format!("unsorted or duplicate {name} edge: {row}"));
            }
            prev = Some(row);
            if !routes.leaves.contains_key(kind) {
                return Err(format!("unbound drive step {kind}"));
            }
            cases.insert((kind.to_owned(), name));
            let (case, turn) = transition_key(name, edge)?;
            if !identities.insert((case, turn)) {
                return Err(format!("ambiguous {name} edge {case}:{turn}"));
            }
            rows.insert(format!(
                "EngineEdge\t{name}\t{case}\t{turn}\t{kind}\t{}",
                blake3::hash(edge.as_bytes())
            ));
        }
    }
    for kind in kinds {
        let (family, selected) = routes.resolve(&kind)?;
        rows.insert(format!("EngineRoute\t{kind}\t{family}\t{selected}"));
        let Leaf {
            model: name,
            handler,
            ..
        } = routes
            .leaves
            .remove(&kind)
            .ok_or_else(|| format!("missing production dispatch: {kind}"))?;
        if !cases.contains(&(kind.clone(), name)) {
            return Err(format!("missing {name} transition for {kind}"));
        }
        rows.insert(format!("EngineDispatch\t{kind}\t{name}\t{handler}"));
    }
    if !routes.leaves.is_empty() {
        return Err(format!("unbound drive edges: {:?}", routes.leaves.keys()));
    }
    Ok(rows)
}

fn transition_key<'a>(family: &str, edge: &'a str) -> Result<(&'a str, u64), String> {
    let mut fields = edge.split('|');
    let case = fields
        .next()
        .filter(|s| !s.is_empty())
        .ok_or("missing replay case")?;
    let turn = match family {
        "scalar_drive" | "suspend_drive" => 0,
        "parallel_drive" | "loop_drive" => fields
            .next()
            .ok_or("missing replay turn")?
            .parse::<u64>()
            .map_err(|e| e.to_string())?,
        "collect_drive" => fields
            .nth(3)
            .ok_or("missing collect execution count")?
            .parse::<u64>()
            .map_err(|e| e.to_string())?
            .checked_sub(1)
            .ok_or("missing collect execution")?,
        _ => return Err(format!("unbound replay family {family}")),
    };
    Ok((case, turn))
}

fn production(root: &Path, rows: &mut BTreeSet<String>) -> Result<Routing, String> {
    let mut routes = Routing::default();
    let mut sources = BTreeSet::new();
    for (base, name) in [
        ("crates/vb_core/src", "engine.rs"),
        ("crates/vb_runtime/src/engine", "mod.rs"),
        ("crates/vb_runtime/src/primitives", "mod.rs"),
    ] {
        source::scan(&root.join(base), name, &mut |path, items| {
            let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
            if !sources.insert(relative.to_owned()) {
                return Ok(());
            }
            let mut hash = blake3::Hasher::new();
            for item in items {
                if matches!(item, Item::Mod(module) if source::excluded(&module.attrs)) {
                    continue;
                }
                hash.update(item.to_token_stream().to_string().as_bytes())
                    .update(&[0]);
                if let Item::Fn(function) = item {
                    bind_dispatch(relative, function, &mut routes)?;
                }
            }
            rows.insert(format!(
                "EngineSource\t{}\t{}",
                relative.display(),
                hash.finalize()
            ));
            Ok(())
        })?;
    }
    Ok(routes)
}

struct Leaf {
    dispatch: String,
    model: &'static str,
    handler: String,
}

#[derive(Default)]
struct Dispatch {
    by_kind: BTreeMap<String, String>,
    fallback: Option<String>,
}

impl Dispatch {
    fn select(&self, kind: &str) -> Result<&str, String> {
        self.by_kind
            .get(kind)
            .or(self.fallback.as_ref())
            .map(String::as_str)
            .ok_or_else(|| format!("unbound dispatch selector: {kind}"))
    }

    fn insert(&mut self, pat: &Pat, target: &str) -> Result<(), String> {
        let path = match pat {
            Pat::Or(or) => {
                for item in &or.cases {
                    self.insert(item, target)?;
                }
                return Ok(());
            }
            Pat::Wild(_) if self.fallback.is_none() => {
                self.fallback = Some(target.to_owned());
                return Ok(());
            }
            Pat::Struct(s) if s.fields.is_empty() && s.rest.is_some() => &s.path,
            Pat::Path(p) => &p.path,
            _ => return Err(format!("unsupported selector: {}", pat.to_token_stream())),
        };
        let name = last(path)?;
        if self.fallback.is_some()
            || self
                .by_kind
                .insert(name.clone(), target.to_owned())
                .is_some()
        {
            return Err(format!("shadowed dispatch selector: {name}"));
        }
        Ok(())
    }
}

fn last(path: &syn::Path) -> Result<String, String> {
    path.segments
        .last()
        .map(|s| s.ident.to_string())
        .ok_or_else(|| "empty dispatch path".into())
}

fn selector(item: &syn::ItemFn) -> Result<Dispatch, String> {
    let [Stmt::Expr(Expr::Match(branches), None)] = item.block.stmts.as_slice() else {
        return Err(format!("unsupported selector body: {}", item.sig.ident));
    };
    let mut table = Dispatch::default();
    for arm in &branches.arms {
        if arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err(format!("conditional selector in {}", item.sig.ident));
        }
        let mut body = arm.body.as_ref();
        if let Expr::Block(block) = body {
            let [Stmt::Expr(value, None)] = block.block.stmts.as_slice() else {
                return Err("unexpected selector block".into());
            };
            body = value;
        }
        if let Expr::Call(call) = body {
            body = call.func.as_ref();
        }
        let Expr::Path(path) = body else {
            return Err("unsupported selector target".into());
        };
        table.insert(&arm.pat, &last(&path.path)?)?;
    }
    Ok(table)
}

#[derive(Default)]
struct Routing {
    families: Dispatch,
    handlers: Dispatch,
    signals: Dispatch,
    leaves: BTreeMap<String, Leaf>,
}

impl Routing {
    fn resolve(&self, kind: &str) -> Result<(&str, &str), String> {
        let family = self.families.select(kind)?;
        let handler = self.handlers.select(family)?;
        let selected = if handler == "dispatch_action_signal" {
            match self.signals.select(kind)? {
                "handle_core_step_once" => "execute_node",
                other => other,
            }
        } else {
            handler
        };
        let expected = self
            .leaves
            .get(kind)
            .ok_or_else(|| format!("missing production dispatch: {kind}"))?
            .dispatch
            .as_str();
        let target = if expected == "execute_boundary_node" {
            "execute_node"
        } else {
            expected
        };
        if selected != target {
            return Err(format!(
                "misrouted {kind}: {family} -> {selected}, expected {target}"
            ));
        }
        Ok((family, selected))
    }
}

fn bind_dispatch(path: &Path, function: &syn::ItemFn, routes: &mut Routing) -> Result<(), String> {
    let dispatch = function.sig.ident.to_string();
    if path.ends_with("execute/dispatch.rs") {
        match dispatch.as_str() {
            "dispatch_family" => routes.families = selector(function)?,
            "dispatch_kind" => routes.handlers = selector(function)?,
            _ => {}
        }
        return Ok(());
    }
    if path.ends_with("execute/dispatch/action_signal.rs")
        && dispatch == "dispatch_action_and_signal"
    {
        routes.signals = selector(function)?;
        return Ok(());
    }
    let (model, boundary) = match dispatch.as_str() {
        "execute_node" | "execute_boundary_node"
            if path.ends_with("vb_core/src/engine/step.rs") =>
        {
            ("scalar_drive", dispatch == "execute_boundary_node")
        }
        "dispatch_signal" | "dispatch_action"
            if path.ends_with("execute/dispatch/action_signal.rs") =>
        {
            ("suspend_drive", false)
        }
        "dispatch_for_each" if path.ends_with("execute/dispatch/iteration.rs") => {
            ("loop_drive", false)
        }
        "dispatch_together" if path.ends_with("execute/dispatch/iteration.rs") => {
            ("parallel_drive", false)
        }
        "dispatch_reduce" | "dispatch_repeat" if path.ends_with("execute/dispatch/compound.rs") => {
            ("loop_drive", false)
        }
        "dispatch_collect" if path.ends_with("execute/dispatch/compound.rs") => {
            ("collect_drive", false)
        }
        "dispatch_concurrent" if path.ends_with("execute/handlers_concurrent.rs") => {
            ("parallel_drive", false)
        }
        _ => return Ok(()),
    };
    let [Stmt::Expr(Expr::Match(branches), None)] = function.block.stmts.as_slice() else {
        return Err(format!("unsupported dispatch body: {dispatch}"));
    };
    for arm in &branches.arms {
        if arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err(format!("conditional dispatch in {dispatch}"));
        }
        let pattern = match &arm.pat {
            Pat::Struct(s) => &s.path,
            Pat::Path(p) => &p.path,
            Pat::Wild(_) | Pat::Ident(_) => continue,
            Pat::Or(_) if boundary => continue,
            _ => return Err(format!("unsupported dispatch pattern in {dispatch}")),
        };
        let kind = pattern
            .segments
            .last()
            .ok_or("empty node path")?
            .ident
            .to_string();
        if boundary && !matches!(kind.as_str(), "Jump" | "Finish") {
            continue;
        }
        let handler = format!("{dispatch}::{}", arm.body.to_token_stream());
        if routes
            .leaves
            .insert(
                kind.clone(),
                Leaf {
                    dispatch: dispatch.clone(),
                    model,
                    handler,
                },
            )
            .is_some()
        {
            return Err(format!("duplicate production drive route: {kind}"));
        }
    }
    Ok(())
}

#[test]
fn cross_family_dispatch_rejected_before_fixture_comparison() -> Result<(), String> {
    let root = crate::runner::root();
    let mut routes = production(root, &mut BTreeSet::new())?;
    let kinds = enum_variants(
        &parse_source(root, KINDS)?,
        "CompiledNodeKind",
        &root.join(KINDS),
    )?;
    for kind in &kinds {
        routes.resolve(kind)?;
    }
    routes
        .signals
        .by_kind
        .insert("SetConst".into(), "dispatch_action".into());
    routes
        .families
        .by_kind
        .insert("WaitUntil".into(), "Together".into());
    for kind in ["SetConst", "WaitUntil"] {
        if !matches!(routes.resolve(kind), Err(error) if error.starts_with("misrouted ")) {
            return Err(format!("incorrect dispatch for {kind} escaped detection"));
        }
    }
    Ok(())
}
