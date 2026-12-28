const CALLS: [&str; 3] = ["loop_width::active", "loop_width::passes", "loop_width::width"];

#[path = "crates/vb_core/src/budget/concurrent/compose.rs"]
mod pin_compose {
fn scaled(child: Metrics, iterations: u64, capacity: u64) -> Result<Metrics, BudgetTraversalError> {
    let mut run = child.scale(iterations)?;
    run.timers = mul(child.timers, capacity)?;
    run.gates = mul(child.gates, capacity)?;
    run.signals = mul(child.signals, capacity)?;
    run.nested()
}

fn single(children: &[Metrics], node: &CompiledNode) -> Result<Metrics, BudgetTraversalError> {
    if children.len() != 1 {
        return Err(StepOutOfBounds { step: node.id });
    }
    children
        .first()
        .copied()
        .ok_or(StepOutOfBounds { step: node.id })
}

fn concurrent_loop(
    node: &CompiledNode,
    children: &[Metrics],
) -> Result<Metrics, BudgetTraversalError> {
    let K::ForEachConcurrentStart { limit, at_once, .. } = node.kind else {
        return Err(StepOutOfBounds { step: node.id });
    };
    let child = single(children, node)?;
    let effective = super::loop_width::width(u64::from(limit.get()), u64::from(at_once.get()));
    let mut run = scaled(child, u64::from(limit.get()), effective)?;
    let total = mul(effective, add(1, u64::from(child.parallel))?)?;
    run.parallel = u16::try_from(total)
        .map_err(|_| BudgetTraversalError::StepCountOverflow { actual: total })?;
    Ok(run)
}

fn legacy_iterations(kind: &K) -> Option<u64> {
    match kind {
        K::ForEachStart { limit, .. } | K::CollectStart { limit, .. } => {
            Some(u64::from(limit.get()))
        }
        K::ReduceStart { limit, .. } => Some(u64::from(*limit)),
        K::RepeatStart { max_attempts, .. } => Some(u64::from(max_attempts.get())),
        _ => None,
    }
}

fn composed(node: &CompiledNode, children: &[Metrics]) -> Result<Metrics, BudgetTraversalError> {
    if let Some(iterations) = legacy_iterations(&node.kind) {
        return scaled(
            single(children, node)?,
            super::loop_width::passes(iterations),
            1,
        );
    }
    match node.kind {
        K::Choose { .. } | K::ChooseSlot { .. } => Ok(choice_group(children)),
        K::TogetherStart { .. }
        | K::TogetherConcurrentStart { .. }
        | K::FirstSuccessStart { .. } => fixed_group(children),
        K::ForEachConcurrentStart { .. } => concurrent_loop(node, children),
        _ => Ok(Metrics::default()),
    }
}

pub(super) fn summarize(
    node: &CompiledNode,
    keys: &[Key],
    cache: &HashMap<Key, Metrics>,
    active: bool,
) -> Result<Metrics, BudgetTraversalError> {
    let kids = children_metrics(keys, cache)?;
    let leaf = Metrics::leaf(node)?;
    let mut child = composed(node, &kids)?;
    if !active {
        child = child.scale(0)?;
        child.parallel = 0;
        return leaf.scale(0)?.combine(child);
    }
    leaf.combine(child)
}
}

#[path = "crates/vb_core/src/budget/concurrent/scope.rs"]
mod pin_scope {
pub(super) fn dependencies(node: &CompiledNode, boundary: Boundary, active: bool) -> Vec<Key> {
    let active = match node.kind {
        crate::workflow::CompiledNodeKind::ForEachConcurrentStart { limit, .. } => {
            super::loop_width::active(active, u64::from(limit.get()))
        }
        _ => active,
    };
    dependencies::build(node, boundary)
        .into_iter()
        .map(|key| Key { active, ..key })
        .collect()
}
}

#[path = "crates/vb_core/src/budget/concurrent/dependencies.rs"]
mod pin_dependencies {
fn lane_deps(branches: &[StepIdx], owner: StepIdx, join: StepIdx) -> Vec<Key> {
    branches
        .iter()
        .map(|b| Key {
            active: true,
            entry: *b,
            boundary: Boundary::Lane { owner, join },
        })
        .collect()
}

fn loop_deps(body: StepIdx, owner: StepIdx, done: StepIdx) -> Vec<Key> {
    vec![Key {
        active: true,
        entry: body,
        boundary: Boundary::Loop { owner, body, done },
    }]
}

fn choose_deps(
    branches: &[impl TargetOf],
    otherwise: Option<StepIdx>,
    boundary: Boundary,
) -> Vec<Key> {
    let mut out = Vec::new();
    if let Some(o) = otherwise {
        out.push(Key {
            entry: o,
            boundary,
            active: true,
        });
    }
    for b in branches {
        out.push(Key {
            active: true,
            entry: b.target(),
            boundary,
        });
    }
    out
}

pub(super) fn build(node: &CompiledNode, boundary: Boundary) -> Vec<Key> {
    match node.kind {
        K::ForEachConcurrentStart { body, join, .. } => lane_deps(&[body], node.id, join),
        K::TogetherConcurrentStart {
            ref branches, join, ..
        }
        | K::FirstSuccessStart {
            ref branches, join, ..
        }
        | K::TogetherStart {
            ref branches, join, ..
        } => lane_deps(branches, node.id, join),
        K::ForEachStart { body, done, .. }
        | K::CollectStart { body, done, .. }
        | K::ReduceStart { body, done, .. }
        | K::RepeatStart { body, done, .. } => loop_deps(body, node.id, done),
        K::Choose {
            ref branches,
            otherwise,
            ..
        } => choose_deps(branches, otherwise.step(), boundary),
        K::ChooseSlot {
            ref branches,
            otherwise,
            ..
        } => choose_deps(branches, otherwise.step(), boundary),
        _ => vec![],
    }
}
}
