const CALLS: [&str; 2] = ["choice_peak::peak", "choice_peak::shape"];

#[path = "crates/vb_core/src/budget/concurrent/metrics.rs"]
mod pin_metrics {
impl Metrics {
    pub(super) fn combine(self, other: Self) -> Result<Self, BudgetTraversalError> {
        Ok(Self {
            steps: add(self.steps, other.steps)?,
            actions: add(self.actions, other.actions)?,
            timers: add(self.timers, other.timers)?,
            gates: add(self.gates, other.gates)?,
            signals: add(self.signals, other.signals)?,
            pages: add(self.pages, other.pages)?,
            items: add(self.items, other.items)?,
            iterations: add(self.iterations, other.iterations)?,
            fanout: super::choice_peak::shape(self.fanout, other.fanout),
            together: super::choice_peak::shape(self.together, other.together),
            repeat: super::choice_peak::shape(self.repeat, other.repeat),
            depth: super::choice_peak::shape(self.depth, other.depth),
            parallel: super::choice_peak::shape(self.parallel, other.parallel),
        })
    }
}

impl Metrics {
    pub(super) fn scale(self, n: u64) -> Result<Self, BudgetTraversalError> {
        Ok(Self {
            steps: mul(self.steps, n)?,
            actions: mul(self.actions, n)?,
            timers: mul(self.timers, n)?,
            gates: mul(self.gates, n)?,
            signals: mul(self.signals, n)?,
            pages: mul(self.pages, n)?,
            items: mul(self.items, n)?,
            iterations: mul(self.iterations, n)?,
            fanout: self.fanout,
            together: self.together,
            repeat: self.repeat,
            depth: self.depth,
            parallel: self.parallel,
        })
    }
}

impl Metrics {
    pub(super) fn maximum(self, other: Self) -> Self {
        Self {
            steps: super::choice_peak::peak(self.steps, other.steps),
            actions: super::choice_peak::peak(self.actions, other.actions),
            timers: super::choice_peak::peak(self.timers, other.timers),
            gates: super::choice_peak::peak(self.gates, other.gates),
            signals: super::choice_peak::peak(self.signals, other.signals),
            pages: super::choice_peak::peak(self.pages, other.pages),
            items: super::choice_peak::peak(self.items, other.items),
            iterations: super::choice_peak::peak(self.iterations, other.iterations),
            fanout: super::choice_peak::shape(self.fanout, other.fanout),
            together: super::choice_peak::shape(self.together, other.together),
            repeat: super::choice_peak::shape(self.repeat, other.repeat),
            depth: super::choice_peak::shape(self.depth, other.depth),
            parallel: super::choice_peak::shape(self.parallel, other.parallel),
        }
    }
}
}

#[path = "crates/vb_core/src/budget/concurrent/compose.rs"]
mod pin_compose {
fn fixed_group(children: &[Metrics]) -> Result<Metrics, BudgetTraversalError> {
    let sum = children
        .iter()
        .try_fold(Metrics::default(), |acc, m| acc.combine(*m))?;
    let lanes: Result<u16, BudgetTraversalError> = children.iter().try_fold(0u16, |p, m| {
        let slot: u64 = add(1, u64::from(m.parallel))?;
        let t = add(u64::from(p), slot)?;
        u16::try_from(t).map_err(|_| BudgetTraversalError::StepCountOverflow { actual: t })
    });
    Ok(Metrics {
        parallel: lanes?,
        depth: sum.nested()?.depth,
        ..sum
    })
}

fn choice_group(children: &[Metrics]) -> Metrics {
    children
        .iter()
        .fold(Metrics::default(), |acc, m| acc.maximum(*m))
}
}

#[path = "crates/vb_core/src/budget/concurrent/engine.rs"]
mod pin_engine {
fn run_step(
    frame: &mut Frame,
    nodes: &[CompiledNode],
    cache: &HashMap<Key, Metrics>,
) -> Result<Option<Key>, BudgetTraversalError> {
    let Some(current) = frame.stack.pop() else {
        return Ok(None);
    };
    if scope::stops(nodes, frame.key.boundary, current)? || frame.visited.contains(&current) {
        return Ok(None);
    }
    let node = scope::node_at(nodes, current)?;
    scope::validate_start(nodes, node)?;
    let keys = scope::dependencies(node, frame.key.boundary, frame.key.active);
    if let Some(key) = keys.iter().find(|key| !cache.contains_key(key)) {
        frame.stack.push(current);
        return Ok(Some(*key));
    }
    frame.visited.insert(current);
    frame.metrics =
        frame
            .metrics
            .combine(compose::summarize(node, &keys, cache, frame.key.active)?)?;
    push_targets(frame, nodes, node)?;
    Ok(None)
}

pub(super) fn analyze(
    nodes: &[CompiledNode],
    entry: StepIdx,
) -> Result<Metrics, BudgetTraversalError> {
    scope::node_at(nodes, entry)?;
    let mut frames = vec![Frame::new(Key {
        entry,
        boundary: Boundary::Run,
        active: true,
    })];
    let mut cache = HashMap::new();
    loop {
        let mut frame = frames
            .pop()
            .ok_or(BudgetTraversalError::StepOutOfBounds { step: entry })?;
        if let Some(key) = run_step(&mut frame, nodes, &cache)? {
            schedule(frame, key, &mut frames, nodes.len())?;
        } else if !frame.stack.is_empty() {
            frames.push(frame);
        } else if frames.is_empty() {
            return Ok(frame.metrics);
        } else {
            let _previous = cache.insert(frame.key, frame.metrics);
        }
    }
}
}
