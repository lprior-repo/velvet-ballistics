//! Graph and state control-flow analysis.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ast::{Exit, Graph, Name, Outcomes, Program, Route, State, StateKind};
use crate::diag::{Code, Finding};

use super::claims;
use super::finding;
use super::{
    GraphStructure, IncomingEdge, MAX_GRAPH_DEPTH, MAX_GRAPHS, MAX_STATES, StateStructure,
    Structure,
};

#[derive(Clone, Debug)]
struct Edge {
    from: String,
    to: Name,
    exit: usize,
    handler: bool,
    field: &'static str,
}

#[derive(Clone, Debug)]
struct RouteFact {
    target: Option<Name>,
    handler: bool,
    field: &'static str,
}

#[derive(Clone, Debug)]
struct GraphUse {
    graph: String,
    state: String,
    target: Name,
    order: usize,
    field: &'static str,
}

#[derive(Default)]
struct StateFacts {
    routes: Vec<RouteFact>,
    uses: Vec<GraphUse>,
    reads_err: bool,
}

pub(super) struct Analysis {
    pub findings: Vec<Finding>,
    pub size_findings: Vec<Finding>,
    order: Vec<String>,
    graphs: BTreeMap<String, GraphStructure>,
}

impl Analysis {
    pub(super) fn structure(self, claims: BTreeMap<String, super::ClaimCounts>) -> Structure {
        Structure {
            graph_order: self.order,
            graphs: self.graphs,
            claims,
        }
    }
}

pub(super) fn analyze(program: &Program) -> Analysis {
    let mut findings = Vec::new();
    let mut size_findings = Vec::new();
    if program.graphs.len() > MAX_GRAPHS {
        size_findings.push(finding::at(
            Code::Size,
            "-",
            None,
            program.header.span,
            "graphs",
            "source_limit",
            "graph_count<=256",
        ));
    }
    let state_count = program.graphs.iter().fold(0usize, |total, graph| {
        total.saturating_add(graph.states.len())
    });
    if state_count > MAX_STATES {
        size_findings.push(finding::at(
            Code::Size,
            "-",
            None,
            program.header.span,
            "states",
            "source_limit",
            "state_count<=4096",
        ));
    }

    let mut graph_map = BTreeMap::new();
    for graph in &program.graphs {
        if graph_map.insert(graph.name.text.clone(), graph).is_some() {
            findings.push(finding::at(
                Code::Duplicate,
                &graph.name.text,
                None,
                graph.name.span,
                "graph",
                "unique",
                "graph_names_unique",
            ));
        }
    }
    if !graph_map.contains_key(&program.header.root.text) {
        findings.push(finding::at(
            Code::Target,
            "-",
            None,
            program.header.root.span,
            "root",
            "graph_exists",
            "root_is_a_graph",
        ));
    }

    let mut all_edges: BTreeMap<String, Vec<Edge>> = BTreeMap::new();
    let mut all_uses: BTreeMap<String, Vec<GraphUse>> = BTreeMap::new();
    for graph in &program.graphs {
        let graph_name = graph.name.text.as_str();
        let mut state_map = BTreeMap::new();
        for state in &graph.states {
            if state_map.insert(state.name.text.clone(), state).is_some() {
                findings.push(finding::at(
                    Code::Duplicate,
                    graph_name,
                    Some(&state.name.text),
                    state.name.span,
                    "node",
                    "unique",
                    "state_names_unique",
                ));
            }
        }
        if !state_map.contains_key(&graph.start.text) {
            findings.push(finding::at(
                Code::Target,
                graph_name,
                None,
                graph.start.span,
                "start",
                "state_exists",
                "start_is_a_state",
            ));
        }

        let mut edges = Vec::new();
        let mut routes = BTreeMap::new();
        let mut uses = Vec::new();
        let mut errors = BTreeSet::new();
        for state in &graph.states {
            let facts = state_facts(graph_name, state);
            if facts.reads_err || matches!(state.kind, StateKind::ReportFail { .. }) {
                errors.insert(state.name.text.clone());
            }
            for (exit, route) in facts.routes.iter().enumerate() {
                let Some(target) = &route.target else {
                    continue;
                };
                if !state_map.contains_key(&target.text) {
                    findings.push(finding::at(
                        Code::Target,
                        graph_name,
                        Some(&state.name.text),
                        target.span,
                        route.field,
                        "state_exists",
                        "next_is_a_state_in_this_graph",
                    ));
                }
                edges.push(Edge {
                    from: state.name.text.clone(),
                    to: target.clone(),
                    exit,
                    handler: route.handler,
                    field: route.field,
                });
            }
            routes.insert(state.name.text.clone(), facts.routes);
            for graph_use in facts.uses {
                if !graph_map.contains_key(&graph_use.target.text) {
                    findings.push(finding::at(
                        Code::Target,
                        graph_name,
                        Some(&graph_use.state),
                        graph_use.target.span,
                        graph_use.field,
                        "graph_exists",
                        "graph_reference_is_declared",
                    ));
                }
                uses.push(graph_use);
            }
            check_handlers(graph_name, state, &state_map, &mut findings);
        }
        check_normal_error_edges(graph_name, &edges, &errors, &mut findings);
        check_state_graph(graph, &state_map, &edges, &routes, &mut findings);
        all_edges.insert(graph_name.to_owned(), edges);
        all_uses.insert(graph_name.to_owned(), uses);
    }

    let owners = check_ownership(program, &graph_map, &all_uses, &mut findings);
    let order = canonical_graph_order(program, &graph_map, &all_uses, &all_edges);
    let graphs = build_graph_structures(
        program,
        &graph_map,
        &owners,
        &all_uses,
        &all_edges,
        &order,
        &mut findings,
    );

    Analysis {
        findings,
        size_findings,
        order,
        graphs,
    }
}

#[allow(clippy::too_many_lines)]
fn state_facts(graph: &str, state: &State) -> StateFacts {
    let mut facts = StateFacts {
        reads_err: state_reads_err(state),
        ..StateFacts::default()
    };
    let mut route =
        |target: Option<&Name>, handler: bool, field: &'static str, facts: &mut StateFacts| {
            facts.routes.push(RouteFact {
                target: target.cloned(),
                handler,
                field,
            });
        };
    let graph_use = |to: &Name, field: &'static str, facts: &mut StateFacts| {
        facts.uses.push(GraphUse {
            graph: graph.to_owned(),
            state: state.name.text.clone(),
            target: to.clone(),
            order: facts.uses.len(),
            field,
        });
    };
    match &state.kind {
        StateKind::Pass(route_) => route_facts(route_, false, "next", &mut route, &mut facts),
        StateKind::Choice { whens, otherwise } => {
            for when in whens {
                route_facts(&when.route, false, "next", &mut route, &mut facts);
            }
            route_facts(otherwise, false, "next", &mut route, &mut facts);
        }
        StateKind::WaitFor { next, .. } | StateKind::WaitUntil { next, .. } => {
            route(Some(next), false, "next", &mut facts);
        }
        StateKind::Task(task) => outcomes_facts(&task.outcomes, &mut route, &mut facts),
        StateKind::Http(http) => outcomes_facts(&http.outcomes, &mut route, &mut facts),
        StateKind::Parallel(parallel) => {
            for branch in &parallel.branches {
                graph_use(&branch.graph, "graph", &mut facts);
            }
            outcomes_facts(&parallel.outcomes, &mut route, &mut facts);
        }
        StateKind::Map(map) => {
            graph_use(&map.processor, "processor", &mut facts);
            outcomes_facts(&map.outcomes, &mut route, &mut facts);
        }
        StateKind::Reduce(reduce) => {
            graph_use(&reduce.processor, "processor", &mut facts);
            outcomes_facts(&reduce.outcomes, &mut route, &mut facts);
        }
        StateKind::Loop(loop_) => {
            graph_use(&loop_.graph, "graph", &mut facts);
            outcomes_facts(&loop_.outcomes, &mut route, &mut facts);
        }
        StateKind::Call(call) => outcomes_facts(&call.outcomes, &mut route, &mut facts),
        StateKind::Ask(ask) => outcomes_facts(&ask.outcomes, &mut route, &mut facts),
        StateKind::Event(event) => outcomes_facts(&event.outcomes, &mut route, &mut facts),
        StateKind::Observe { outcomes, .. } => {
            outcomes_facts(outcomes, &mut route, &mut facts);
        }
        StateKind::Succeed(_) | StateKind::Fail { .. } | StateKind::ReportFail { .. } => {
            route(None, false, "next", &mut facts);
        }
    }
    facts
}

fn route_facts(
    route_: &Route,
    handler: bool,
    field: &'static str,
    route: &mut impl FnMut(Option<&Name>, bool, &'static str, &mut StateFacts),
    facts: &mut StateFacts,
) {
    match &route_.exit {
        Exit::Next(next) => route(Some(next), handler, field, facts),
        Exit::Succeed(_) | Exit::Fail { .. } => route(None, handler, field, facts),
    }
}

fn outcomes_facts(
    outcomes: &Outcomes,
    route: &mut impl FnMut(Option<&Name>, bool, &'static str, &mut StateFacts),
    facts: &mut StateFacts,
) {
    route_facts(&outcomes.ok, false, "ok", route, facts);
    for handler in &outcomes.handlers {
        route(Some(&handler.next), true, "err", facts);
    }
}

fn state_outcomes(state: &State) -> Option<&Outcomes> {
    match &state.kind {
        StateKind::Task(task) => Some(&task.outcomes),
        StateKind::Http(http) => Some(&http.outcomes),
        StateKind::Parallel(parallel) => Some(&parallel.outcomes),
        StateKind::Map(map) => Some(&map.outcomes),
        StateKind::Reduce(reduce) => Some(&reduce.outcomes),
        StateKind::Loop(loop_) => Some(&loop_.outcomes),
        StateKind::Call(call) => Some(&call.outcomes),
        StateKind::Ask(ask) => Some(&ask.outcomes),
        StateKind::Event(event) => Some(&event.outcomes),
        StateKind::Observe { outcomes, .. } => Some(outcomes),
        _ => None,
    }
}

fn check_handlers(
    graph: &str,
    state: &State,
    states: &BTreeMap<String, &State>,
    findings: &mut Vec<Finding>,
) {
    let Some(outcomes) = state_outcomes(state) else {
        return;
    };
    let valid_last = outcomes
        .handlers
        .last()
        .is_some_and(|handler| handler.on == crate::ast::Errors::All);
    if !valid_last {
        let span = outcomes
            .handlers
            .last()
            .map_or(state.span, |handler| handler.span);
        findings.push(finding::at(
            Code::Handler,
            graph,
            Some(&state.name.text),
            span,
            "err",
            "final_catch_all",
            "last_handler.on==[*]",
        ));
    }
    for handler in &outcomes.handlers {
        let Some(target) = states.get(&handler.next.text) else {
            continue;
        };
        let allowed = matches!(
            target.kind,
            StateKind::Pass(_)
                | StateKind::Succeed(_)
                | StateKind::Fail { .. }
                | StateKind::ReportFail { .. }
        );
        if !allowed {
            findings.push(finding::at(
                Code::Handler,
                graph,
                Some(&state.name.text),
                handler.next.span,
                "err",
                "handler_target_kind",
                "handler_target_kind in {pass,succeed,fail,report_fail}",
            ));
        }
    }
}

fn check_normal_error_edges(
    graph: &str,
    edges: &[Edge],
    errors: &BTreeSet<String>,
    findings: &mut Vec<Finding>,
) {
    for edge in edges.iter().filter(|edge| !edge.handler) {
        if !errors.contains(&edge.to.text) {
            continue;
        }
        findings.push(finding::at(
            Code::Handler,
            graph,
            Some(&edge.from),
            edge.to.span,
            edge.field,
            "error_state_incoming",
            "error_state_has_only_handler_incoming_edges",
        ));
    }
}

fn check_state_graph(
    graph: &Graph,
    states: &BTreeMap<String, &State>,
    edges: &[Edge],
    routes: &BTreeMap<String, Vec<RouteFact>>,
    findings: &mut Vec<Finding>,
) {
    let graph_name = graph.name.text.as_str();
    let mut reachable = BTreeSet::new();
    let mut work = vec![graph.start.text.clone()];
    while let Some(name) = work.pop() {
        if !reachable.insert(name.clone()) {
            continue;
        }
        for edge in edges
            .iter()
            .filter(|edge| edge.from == name && states.contains_key(&edge.to.text))
        {
            work.push(edge.to.text.clone());
        }
    }
    for name in states.keys() {
        if !reachable.contains(name) {
            let span = states.get(name).map_or(graph.span, |state| state.span);
            findings.push(finding::at(
                Code::Orphan,
                graph_name,
                Some(name),
                span,
                "node",
                "reachable_from_start",
                "start_reaches_every_state",
            ));
        }
    }

    // Handler edges are reachability and data-flow edges, not `next` edges in
    // the acyclic control graph. In particular, a handler may return to a pass.
    let mut indegree: BTreeMap<String, usize> =
        states.keys().map(|name| (name.clone(), 0usize)).collect();
    for edge in edges.iter().filter(|edge| !edge.handler) {
        if let Some(count) = indegree.get_mut(&edge.to.text) {
            *count = count.saturating_add(1);
        }
    }
    let mut queue: VecDeque<String> = indegree
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(name, _)| name.clone())
        .collect();
    let mut visited = BTreeSet::new();
    while let Some(name) = queue.pop_front() {
        if !visited.insert(name.clone()) {
            continue;
        }
        for edge in edges
            .iter()
            .filter(|edge| edge.from == name && !edge.handler)
        {
            if let Some(count) = indegree.get_mut(&edge.to.text) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    queue.push_back(edge.to.text.clone());
                }
            }
        }
    }
    if visited.len() != states.len() {
        findings.push(finding::at(
            Code::Cycle,
            graph_name,
            None,
            graph.span,
            "next",
            "acyclic",
            "state_next_edges_are_acyclic",
        ));
    }

    // A state ends only when every one of its exits ends. This least fixed
    // point handles mixed next/succeed/fail choices without path enumeration.
    let mut ending = BTreeSet::new();
    let mut changed = true;
    while changed {
        changed = false;
        for name in states.keys() {
            if ending.contains(name) {
                continue;
            }
            let Some(exits) = routes.get(name) else {
                continue;
            };
            if exits.iter().any(|exit| {
                exit.target
                    .as_ref()
                    .is_some_and(|target| !states.contains_key(&target.text))
            }) {
                continue;
            }
            if !exits.is_empty()
                && exits.iter().all(|exit| {
                    exit.target
                        .as_ref()
                        .is_none_or(|target| ending.contains(&target.text))
                })
            {
                ending.insert(name.clone());
                changed = true;
            }
        }
    }
    for (name, state) in states {
        let has_unknown_target = routes.get(name).is_some_and(|exits| {
            exits.iter().any(|exit| {
                exit.target
                    .as_ref()
                    .is_some_and(|target| !states.contains_key(&target.text))
            })
        });
        if reachable.contains(name) && !ending.contains(name) && !has_unknown_target {
            findings.push(finding::at(
                Code::Target,
                graph_name,
                Some(name),
                state.span,
                "next",
                "every_path_ends",
                "every_path_reaches_succeed_or_fail",
            ));
        }
    }
}

fn check_ownership(
    program: &Program,
    graphs: &BTreeMap<String, &Graph>,
    uses: &BTreeMap<String, Vec<GraphUse>>,
    findings: &mut Vec<Finding>,
) -> BTreeMap<String, Vec<GraphUse>> {
    let mut by_target: BTreeMap<String, Vec<GraphUse>> = BTreeMap::new();
    for graph_uses in uses.values() {
        for graph_use in graph_uses {
            if graphs.contains_key(&graph_use.target.text) {
                by_target
                    .entry(graph_use.target.text.clone())
                    .or_default()
                    .push(graph_use.clone());
            }
        }
    }
    for (name, graph) in graphs {
        let target_uses = by_target.get(name).map_or(&[][..], Vec::as_slice);
        if name == &program.header.root.text {
            for graph_use in target_uses {
                findings.push(finding::at(
                    Code::Owner,
                    &graph_use.graph,
                    Some(&graph_use.state),
                    graph_use.target.span,
                    graph_use.field,
                    "root_unused",
                    "root_graph_has_no_user",
                ));
            }
        } else if target_uses.is_empty() {
            findings.push(finding::at(
                Code::Orphan,
                name,
                None,
                graph.span,
                "graph",
                "has_exactly_one_user",
                "nonroot_graph_has_one_user",
            ));
        } else {
            for graph_use in target_uses.iter().skip(1) {
                findings.push(finding::at(
                    Code::Owner,
                    &graph_use.graph,
                    Some(&graph_use.state),
                    graph_use.target.span,
                    graph_use.field,
                    "exactly_one_user",
                    "nonroot_graph_has_exactly_one_user",
                ));
            }
        }
    }

    let mut reported = BTreeSet::new();
    for name in graphs.keys() {
        let mut seen = BTreeSet::new();
        let mut current = name.clone();
        loop {
            if !seen.insert(current.clone()) {
                if reported.insert(current.clone())
                    && let Some(graph) = graphs.get(&current)
                {
                    findings.push(finding::at(
                        Code::Cycle,
                        &current,
                        None,
                        graph.span,
                        "graph",
                        "ownership_acyclic",
                        "graph_ownership_is_a_tree",
                    ));
                }
                break;
            }
            let Some(parents) = by_target.get(&current) else {
                break;
            };
            let Some(parent) = parents.first() else {
                break;
            };
            current = parent.graph.clone();
        }
    }
    by_target
}

fn canonical_graph_order(
    program: &Program,
    graphs: &BTreeMap<String, &Graph>,
    uses: &BTreeMap<String, Vec<GraphUse>>,
    edges: &BTreeMap<String, Vec<Edge>>,
) -> Vec<String> {
    let mut orders = BTreeMap::new();
    for (name, graph) in graphs {
        let empty = Vec::new();
        let graph_edges = edges.get(name).unwrap_or(&empty);
        orders.insert(name.clone(), canonical_state_order(graph, graph_edges));
    }
    let mut ordered_uses = BTreeMap::new();
    for (name, graph_uses) in uses {
        let positions = orders.get(name);
        let mut sorted = graph_uses.clone();
        sorted.sort_by_key(|graph_use| {
            let state_position = positions
                .and_then(|order| order.iter().position(|name| name == &graph_use.state))
                .unwrap_or(usize::MAX);
            (state_position, graph_use.order)
        });
        ordered_uses.insert(name.clone(), sorted);
    }

    let mut order = Vec::new();
    let mut work = vec![program.header.root.text.clone()];
    let mut seen = BTreeSet::new();
    while let Some(name) = work.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        order.push(name.clone());
        let graph_uses = ordered_uses.get(&name).map_or(&[][..], Vec::as_slice);
        for child in graph_uses.iter().rev() {
            work.push(child.target.text.clone());
        }
    }
    order
}

#[allow(clippy::too_many_lines)]
fn build_graph_structures(
    program: &Program,
    graphs: &BTreeMap<String, &Graph>,
    owners: &BTreeMap<String, Vec<GraphUse>>,
    uses: &BTreeMap<String, Vec<GraphUse>>,
    edges: &BTreeMap<String, Vec<Edge>>,
    graph_order: &[String],
    findings: &mut Vec<Finding>,
) -> BTreeMap<String, GraphStructure> {
    let mut result = BTreeMap::new();
    let mut depths = BTreeMap::new();
    for name in graph_order {
        let depth = if name == &program.header.root.text {
            1usize
        } else {
            owners
                .get(name)
                .and_then(|uses| uses.first())
                .and_then(|graph_use| depths.get(&graph_use.graph).copied())
                .and_then(|parent: usize| parent.checked_add(1))
                .unwrap_or(1usize)
        };
        depths.insert(name.clone(), depth);
        if depth > MAX_GRAPH_DEPTH
            && let Some(graph) = graphs.get(name)
        {
            findings.push(finding::at(
                Code::Owner,
                name,
                None,
                graph.span,
                "graph",
                "ownership_depth",
                "graph_depth<=16",
            ));
        }
        let graph = graphs.get(name).copied();
        let empty = Vec::new();
        let graph_edges = edges.get(name).unwrap_or(&empty);
        let state_order =
            graph.map_or_else(Vec::new, |graph| canonical_state_order(graph, graph_edges));
        let positions: BTreeMap<String, usize> = state_order
            .iter()
            .enumerate()
            .map(|(index, name)| (name.clone(), index))
            .collect();
        let mut incoming: BTreeMap<String, Vec<IncomingEdge>> = state_order
            .iter()
            .map(|name| (name.clone(), Vec::new()))
            .collect();
        for edge in graph_edges {
            if let Some(target) = incoming.get_mut(&edge.to.text) {
                target.push(IncomingEdge {
                    from: edge.from.clone(),
                    exit: edge.exit,
                    handler: edge.handler,
                });
            }
        }
        for target in incoming.values_mut() {
            target.sort_by_key(|edge| {
                (
                    positions.get(&edge.from).copied().unwrap_or(usize::MAX),
                    edge.exit,
                    edge.handler,
                )
            });
        }
        let states = state_order
            .iter()
            .map(|name| {
                let incoming = incoming.remove(name).unwrap_or_default();
                (name.clone(), StateStructure { incoming })
            })
            .collect();
        let mut children = uses.get(name).cloned().unwrap_or_default();
        children.sort_by_key(|child| {
            (
                positions.get(&child.state).copied().unwrap_or(usize::MAX),
                child.order,
            )
        });
        let parent = if name == &program.header.root.text {
            None
        } else {
            owners
                .get(name)
                .and_then(|uses| uses.first())
                .map(|graph_use| graph_use.graph.clone())
        };
        result.insert(
            name.clone(),
            GraphStructure {
                parent,
                children: children
                    .into_iter()
                    .map(|child| child.target.text)
                    .collect(),
                depth,
                state_order,
                states,
            },
        );
    }
    result
}

fn canonical_state_order(graph: &Graph, edges: &[Edge]) -> Vec<String> {
    let mut indegree: BTreeMap<String, usize> = graph
        .states
        .iter()
        .map(|state| (state.name.text.clone(), 0usize))
        .collect();
    for edge in edges {
        if let Some(count) = indegree.get_mut(&edge.to.text) {
            *count = count.saturating_add(1);
        }
    }
    let mut queue = VecDeque::new();
    let mut queued = BTreeSet::new();
    if indegree.contains_key(&graph.start.text) {
        queue.push_back(graph.start.text.clone());
        queued.insert(graph.start.text.clone());
    }
    let mut order = Vec::new();
    let mut placed = BTreeSet::new();
    while let Some(name) = queue.pop_front() {
        if !placed.insert(name.clone()) {
            continue;
        }
        order.push(name.clone());
        let mut outgoing: Vec<&Edge> = edges.iter().filter(|edge| edge.from == name).collect();
        outgoing.sort_by_key(|edge| (edge.exit, edge.handler, edge.to.text.clone()));
        for edge in outgoing {
            let Some(count) = indegree.get_mut(&edge.to.text) else {
                continue;
            };
            *count = count.saturating_sub(1);
            if *count == 0 && queued.insert(edge.to.text.clone()) {
                queue.push_back(edge.to.text.clone());
            }
        }
    }
    if order.len() != graph.states.len() {
        let mut rest: Vec<String> = graph
            .states
            .iter()
            .map(|state| state.name.text.clone())
            .filter(|name| !placed.contains(name))
            .collect();
        rest.sort();
        order.extend(rest);
    }
    order
}

fn state_reads_err(state: &State) -> bool {
    claims::state_reads(state, "err")
}
