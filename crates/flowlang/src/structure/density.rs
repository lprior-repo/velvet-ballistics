//! Per-graph assertion counts and the five Density rules.

use std::collections::BTreeMap;

use crate::ast::{Assertion, Claim, Graph, Program, Route, State, StateKind};
use crate::diag::{Code, Finding};

use super::claims;
use super::finding;
use super::{ClaimCounts, Density, GraphEnd};

pub(super) fn counts(program: &Program, density: &Density<'_>) -> BTreeMap<String, ClaimCounts> {
    program
        .graphs
        .iter()
        .map(|graph| {
            let mut unique = BTreeMap::<String, bool>::new();
            for assertion in graph.requires.iter().chain(&graph.ensures) {
                add(graph, assertion, density, &mut unique);
            }
            for state in &graph.states {
                for assertion in state
                    .asserts
                    .iter()
                    .chain(operation_assertions(&state.kind))
                {
                    add(graph, assertion, density, &mut unique);
                }
            }
            let mut counts = ClaimCounts::default();
            for redundant in unique.values() {
                counts.total = counts.total.saturating_add(1);
                if *redundant {
                    counts.redundant = counts.redundant.saturating_add(1);
                } else {
                    counts.other = counts.other.saturating_add(1);
                }
            }
            (graph.name.text.clone(), counts)
        })
        .collect()
}

fn add(
    graph: &Graph,
    assertion: &Assertion,
    density: &Density<'_>,
    unique: &mut BTreeMap<String, bool>,
) {
    if !claims::eligible(assertion) {
        return;
    }
    let redundant = (density.redundant)(graph, assertion);
    unique
        .entry(claims::equal_form(assertion))
        .and_modify(|old| *old = *old && redundant)
        .or_insert(redundant);
}

pub(crate) fn operation_assertions(kind: &StateKind) -> &[Assertion] {
    match kind {
        StateKind::Task(task) => &task.expects,
        StateKind::Http(http) => &http.expects,
        StateKind::Call(call) => &call.expects,
        StateKind::Ask(ask) => &ask.expects,
        StateKind::Event(event) => &event.expects,
        _ => &[],
    }
}

pub(super) fn findings(
    program: &Program,
    density: &Density<'_>,
    counts: &BTreeMap<String, ClaimCounts>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for graph in &program.graphs {
        let name = graph.name.text.as_str();
        let input_unrestricted = (density.unrestricted)(&graph.input, GraphEnd::Input);
        let result_unrestricted = (density.unrestricted)(&graph.result, GraphEnd::Result);
        let actual = counts.get(name).copied().unwrap_or_default();
        if !input_unrestricted && !has(graph, Claim::Requires) {
            push(
                graph,
                None,
                graph.span,
                "requires",
                "at_least_one",
                "requires_reads_in",
                &mut findings,
            );
        }
        if !result_unrestricted && !has(graph, Claim::Ensures) {
            push(
                graph,
                None,
                graph.span,
                "ensures",
                "at_least_one",
                "ensures_reads_out",
                &mut findings,
            );
        }
        if !input_unrestricted && !has(graph, Claim::Never) {
            push(
                graph,
                None,
                graph.span,
                "never",
                "at_least_one",
                "never_reads_in_or_slot",
                &mut findings,
            );
        }
        let n = if input_unrestricted {
            graph
                .states
                .iter()
                .filter(|state| !state.uses.is_empty())
                .count()
                / 2
        } else {
            graph.states.len().div_ceil(2).max(2)
        };
        let minimum = density
            .demands
            .get(name)
            .and_then(|demand| demand.assertions)
            .unwrap_or_else(|| u64::try_from(n).unwrap_or(u64::MAX));
        if actual.total < minimum {
            push(
                graph,
                None,
                graph.span,
                "asserts",
                "density_minimum",
                &format!("distinct_claims>={minimum}"),
                &mut findings,
            );
        }
        for state in &graph.states {
            let Some(outcomes) = operation_outcomes(&state.kind) else {
                continue;
            };
            if route_reads_res(&outcomes.ok)
                && !operation_assertions(&state.kind).iter().any(|assertion| {
                    assertion.claim == Claim::Expect && claims::assertion_reads(assertion, &["res"])
                })
            {
                push(
                    graph,
                    Some(state),
                    outcomes.ok.span,
                    "ok",
                    "expect_for_res",
                    "expect_reads_res",
                    &mut findings,
                );
            }
        }
        if let Some(demand) = density.demands.get(name) {
            for (required, claim, field) in [
                (demand.requires, Claim::Requires, "requires"),
                (demand.ensures, Claim::Ensures, "ensures"),
                (demand.never, Claim::Never, "never"),
            ] {
                if required && !has(graph, claim) {
                    push(
                        graph,
                        None,
                        graph.span,
                        field,
                        "host_demand",
                        "required_claim_present",
                        &mut findings,
                    );
                }
            }
        }
    }
    findings
}

fn has(graph: &Graph, wanted: Claim) -> bool {
    graph
        .requires
        .iter()
        .chain(&graph.ensures)
        .chain(graph.states.iter().flat_map(|state| {
            state
                .asserts
                .iter()
                .chain(operation_assertions(&state.kind))
        }))
        .any(|assertion| assertion.claim == wanted && claims::eligible(assertion))
}

fn operation_outcomes(kind: &StateKind) -> Option<&crate::ast::Outcomes> {
    match kind {
        StateKind::Task(task) => Some(&task.outcomes),
        StateKind::Http(http) => Some(&http.outcomes),
        StateKind::Call(call) => Some(&call.outcomes),
        StateKind::Ask(ask) => Some(&ask.outcomes),
        StateKind::Event(event) => Some(&event.outcomes),
        _ => None,
    }
}

fn route_reads_res(route: &Route) -> bool {
    route
        .set
        .iter()
        .any(|binding| claims::expr_reads(&binding.value, "res"))
        || match &route.exit {
            crate::ast::Exit::Next(_) => false,
            crate::ast::Exit::Succeed(expr) => claims::expr_reads(expr, "res"),
            crate::ast::Exit::Fail { err, cause } => {
                claims::expr_reads(err, "res") || claims::expr_reads(cause, "res")
            }
        }
}

fn push(
    graph: &Graph,
    state: Option<&State>,
    span: crate::ast::Span,
    field: &str,
    rule: &str,
    need: &str,
    out: &mut Vec<Finding>,
) {
    out.push(finding::at(
        Code::Density,
        &graph.name.text,
        state.map(|state| state.name.text.as_str()),
        span,
        field,
        rule,
        need,
    ));
}
