//! Phase 2: graph structure, handlers and assertion density.
//!
//! Types are resolved in phase 3.  [`Density`] therefore receives the unresolved
//! type name through a callback rather than trying to decide unrestrictedness here.

use std::collections::BTreeMap;

use crate::ast::{Assertion, Graph, Name, Program};
use crate::diag::{Code, Finding, Phase};

mod claims;
mod density;
mod graphs;
#[cfg(test)]
mod tests;

/// The greatest ownership depth, counting the root graph.
pub const MAX_GRAPH_DEPTH: usize = 16;
/// The source limit for graphs.  It is checked here too because callers can build
/// an AST by hand without running the parser.
pub const MAX_GRAPHS: usize = 256;
/// The source limit for states across a file.
pub const MAX_STATES: usize = 4_096;

/// Which end of a graph a host is describing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphEnd {
    Input,
    Result,
}

/// A host's optional higher density demand for one graph.
///
/// These demands can only add to the specification's minima.  `assertions` is a
/// minimum number of distinct, eligible claims after the equal-form normalization.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Demand {
    pub assertions: Option<u64>,
    pub requires: bool,
    pub ensures: bool,
    pub never: bool,
}

/// Host-supplied information that phase 2 cannot derive from the syntax tree.
///
/// `unrestricted` receives the graph's input or result type name.  A host that has
/// resolved types answers whether that type equals its kind form.  The conservative
/// default answers `false`, which asks for the ordinary assertions.
/// `redundant` identifies claims already implied by declared types.  Redundant
/// claims still count towards density.  `demands` contains optional higher minima,
/// keyed by graph name.
pub struct Density<'a> {
    pub unrestricted: &'a dyn Fn(&Name, GraphEnd) -> bool,
    pub redundant: &'a dyn Fn(&Graph, &Assertion) -> bool,
    pub demands: BTreeMap<String, Demand>,
}

impl Default for Density<'_> {
    fn default() -> Self {
        fn restricted(_: &Name, _: GraphEnd) -> bool {
            false
        }
        fn not_redundant(_: &Graph, _: &Assertion) -> bool {
            false
        }
        Self {
            unrestricted: &restricted,
            redundant: &not_redundant,
            demands: BTreeMap::new(),
        }
    }
}

/// Numbers reported by `flow check` and `flow build` for one graph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClaimCounts {
    /// Distinct eligible claims, including redundant ones.
    pub total: u64,
    /// Distinct eligible claims implied by declared types alone.
    pub redundant: u64,
    /// Distinct eligible claims not implied by declared types alone.
    pub other: u64,
}

/// One incoming state edge.  `exit` is the zero-based exit number at `from`;
/// handler exits follow the operation's `ok` exit in source order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingEdge {
    pub from: String,
    pub exit: usize,
    pub handler: bool,
}

/// Canonical state order and incoming edges for one state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateStructure {
    pub incoming: Vec<IncomingEdge>,
}

/// The ownership and canonical control-flow information for one graph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphStructure {
    pub parent: Option<String>,
    pub children: Vec<String>,
    /// One for the root, and one more than its parent for every other graph.
    pub depth: usize,
    pub state_order: Vec<String>,
    pub states: BTreeMap<String, StateStructure>,
}

/// Successful phase 2 output for later admission phases.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Structure {
    /// Depth-first canonical graph order, beginning with the root.
    pub graph_order: Vec<String>,
    pub graphs: BTreeMap<String, GraphStructure>,
    pub claims: BTreeMap<String, ClaimCounts>,
}

/// Counts distinct eligible claims without requiring the rest of phase 2 to pass.
/// This is useful to reporters, which must print counts alongside findings.
#[must_use]
pub fn claim_counts(program: &Program, density: &Density<'_>) -> BTreeMap<String, ClaimCounts> {
    density::counts(program, density)
}

/// Applies all phase 2 structural rules to an AST.
///
/// Findings are sorted by source position and then code, and capped at 64 as the
/// Diagnostics section requires.  No parser or resolved type table is needed.
pub fn check(program: &Program, density: &Density<'_>) -> Phase<Structure> {
    let mut analysis = graphs::analyze(program);
    let counts = density::counts(program, density);
    analysis
        .findings
        .extend(density::findings(program, density, &counts));
    analysis.findings.extend(analysis.size_findings.clone());
    finding::sort_and_cap(&mut analysis.findings);
    if !analysis.findings.is_empty() {
        return Err(analysis.findings);
    }
    Ok(analysis.structure(counts))
}

mod finding {
    use super::{Code, Finding};

    pub(super) fn sort_and_cap(findings: &mut Vec<Finding>) {
        findings.sort_by(|left, right| {
            left.span
                .cmp(&right.span)
                .then_with(|| left.code.cmp(&right.code))
                .then_with(|| left.at.cmp(&right.at))
                .then_with(|| left.field.cmp(&right.field))
                .then_with(|| left.rule.cmp(&right.rule))
                .then_with(|| left.need.cmp(&right.need))
        });
        findings.truncate(64);
    }

    #[must_use]
    pub(super) fn at(
        code: Code,
        graph: &str,
        state: Option<&str>,
        span: crate::ast::Span,
        field: &str,
        rule: &str,
        need: &str,
    ) -> Finding {
        let mut finding = Finding::new(code, span);
        finding.at = state.map_or_else(|| graph.to_owned(), |state| format!("{graph}.{state}"));
        finding.field = field.to_owned();
        finding.rule = rule.to_owned();
        finding.need = need.to_owned();
        finding
    }
}
