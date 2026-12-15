//! TLC 1.8.0 disk graph parser shared by the timer projections.
//! Validate every successor set before emitting a shortest trace per edge.
use super::Result;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) fn traces<State: Clone + Ord + std::fmt::Debug>(
    dot: &str,
    init: State,
    (nodes, transitions): (usize, usize),
    parse_state: fn(&str) -> Result<State>,
    successors: fn(&State) -> BTreeSet<State>,
    token: fn(&State) -> String,
) -> Result<BTreeSet<String>> {
    let mut states = BTreeMap::new();
    let mut edges = Vec::new();
    for line in dot.lines() {
        if matches!(
            line,
            "strict digraph DiskGraph {"
                | "node [shape=box,style=rounded]"
                | "nodesep=0.35;"
                | "subgraph cluster_graph {"
                | "color=\"white\";"
                | "}"
        ) || line.starts_with("{rank = same; ")
        {
            continue;
        }
        let (id, rest) = line.split_once(' ').ok_or("malformed graph record")?;
        let id = id.parse::<i64>()?;
        if let Some(edge) = rest.strip_prefix("-> ") {
            let to = edge
                .strip_suffix(r#" [label="",color="black",fontcolor="black"];"#)
                .ok_or("bad edge")?
                .parse::<i64>()?;
            edges.push((id, to));
            continue;
        }
        let record = rest.strip_prefix("[label=\"").ok_or("bad node")?;
        // A sequence of quoted rows can contain escaped quotes before commas.
        let label = record
            .strip_suffix("\",style = filled]")
            .or_else(|| record.split_once("\",tooltip=\"").map(|(label, _)| label))
            .ok_or("missing node style")?;
        let state = parse_state(label)?;
        let expected = if state == init {
            format!("{label}\",style = filled]")
        } else {
            format!("{label}\",tooltip=\"{label}\"];")
        };
        if record != expected || states.insert(id, state).is_some() {
            return Err("inconsistent node or duplicate ID".into());
        }
    }
    let mut graph: BTreeMap<_, BTreeSet<State>> = states
        .values()
        .cloned()
        .map(|s| (s, BTreeSet::new()))
        .collect();
    if states.len() != nodes || graph.len() != nodes || edges.len() != transitions {
        return Err(
            format!("expected {nodes} distinct states and {transitions} transitions").into(),
        );
    }
    for (from, to) in edges {
        let origin = states.get(&from).ok_or("unknown source")?;
        let target = states.get(&to).ok_or("unknown target")?;
        if !graph
            .get_mut(origin)
            .ok_or("missing origin")?
            .insert(target.clone())
        {
            return Err("duplicate transition".into());
        }
    }

    // Use semantic state ordering for shortest path ties. DOT IDs and ordering
    // are implementation details and cannot affect the generated fixture.
    let mut seen = BTreeSet::from([init.clone()]);
    let mut pending = VecDeque::from([(init, String::new())]);
    let mut output = BTreeSet::new();
    while let Some((source, path)) = pending.pop_front() {
        let targets = graph.get(&source).ok_or("missing initial state")?;
        if *targets != successors(&source) {
            return Err(format!("incorrect timer successors for {source:?}").into());
        }
        for target in targets {
            let trace = if path.is_empty() {
                token(target)
            } else {
                format!("{path} {}", token(target))
            };
            if seen.insert(target.clone()) {
                pending.push_back((target.clone(), trace.clone()));
            }
            output.insert(trace);
        }
    }
    if seen.len() != nodes || output.len() != transitions {
        return Err("incomplete graph traversal".into());
    }
    Ok(output)
}
