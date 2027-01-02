//! Exact semantic decisions for regular languages.

use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

use super::automaton::Automaton;
use super::range::{utf8_ranges, utf8_width};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LengthSet {
    least: u64,
    greatest: Option<u64>,
    finite_count: Option<u128>,
}

impl LengthSet {
    pub(super) fn none() -> Self {
        Self {
            least: 0,
            greatest: Some(0),
            finite_count: Some(0),
        }
    }

    pub(super) fn interval(lo: u64, hi: Option<u64>) -> Self {
        Self {
            least: lo,
            greatest: hi,
            finite_count: None,
        }
    }

    pub(super) fn singleton(length: u64) -> Self {
        Self {
            least: length,
            greatest: Some(length),
            finite_count: Some(1),
        }
    }

    pub(super) fn bounds(&self) -> (u64, Option<u64>) {
        (self.least, self.greatest)
    }

    pub(super) fn count_up_to(&self, limit: u64) -> Option<u64> {
        let count = self.finite_count?;
        if count > u128::from(limit) {
            None
        } else {
            u64::try_from(count).ok()
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    next: usize,
    width: u64,
    multiplicity: u128,
}

pub(super) fn lengths(automaton: &Automaton) -> LengthSet {
    Graph::new(automaton).map_or_else(LengthSet::none, |graph| graph.decisions())
}

struct Graph {
    start: usize,
    outgoing: Vec<Vec<Edge>>,
    accepting: BTreeSet<usize>,
    useful: BTreeSet<usize>,
}

impl Graph {
    fn new(automaton: &Automaton) -> Option<Self> {
        let outgoing = weighted_edges(automaton);
        let reachable = reachable_from(automaton.start, &outgoing)?;
        let coaccessible = coaccessible(automaton, &outgoing);
        let useful: BTreeSet<usize> = reachable.intersection(&coaccessible).copied().collect();
        let accepting = automaton
            .states
            .iter()
            .enumerate()
            .filter(|(index, state)| state.accepting && useful.contains(index))
            .map(|(index, _)| index)
            .collect();
        Some(Self {
            start: automaton.start,
            outgoing,
            accepting,
            useful,
        })
    }

    fn decisions(&self) -> LengthSet {
        if self.useful.is_empty() {
            return LengthSet::none();
        }
        let Some(least) = self.least_length() else {
            return LengthSet::none();
        };
        if self.infinite() {
            return LengthSet {
                least,
                greatest: None,
                finite_count: None,
            };
        }
        let Some(order) = self.topological_order() else {
            return LengthSet::none();
        };
        let mut greatest: Vec<Option<u64>> = vec![None; self.outgoing.len()];
        let mut counts = vec![0_u128; self.outgoing.len()];
        for state in order.into_iter().rev() {
            let mut state_greatest = self.accepting.contains(&state).then_some(0);
            let mut state_count = u128::from(self.accepting.contains(&state));
            let Some(outgoing) = self.outgoing.get(state) else {
                continue;
            };
            for edge in outgoing {
                if !self.useful.contains(&edge.next) {
                    continue;
                }
                if let Some(next_greatest) = greatest.get(edge.next).copied().flatten() {
                    if let Some(total) = next_greatest.checked_add(edge.width) {
                        state_greatest = Some(state_greatest.map_or(total, |old| old.max(total)));
                    }
                }
                let next_count = counts.get(edge.next).copied().unwrap_or(0);
                state_count =
                    state_count.saturating_add(next_count.saturating_mul(edge.multiplicity));
            }
            if let Some(slot) = greatest.get_mut(state) {
                *slot = state_greatest;
            }
            if let Some(slot) = counts.get_mut(state) {
                *slot = state_count;
            }
        }
        LengthSet {
            least,
            greatest: greatest.get(self.start).copied().flatten(),
            finite_count: counts.get(self.start).copied(),
        }
    }

    fn least_length(&self) -> Option<u64> {
        let mut distances = vec![None; self.outgoing.len()];
        if let Some(slot) = distances.get_mut(self.start) {
            *slot = Some(0);
        }
        let mut heap = BinaryHeap::from([(std::cmp::Reverse(0_u64), self.start)]);
        while let Some((std::cmp::Reverse(length), state)) = heap.pop() {
            if distances.get(state).copied().flatten() != Some(length) {
                continue;
            }
            if self.accepting.contains(&state) {
                return Some(length);
            }
            let Some(outgoing) = self.outgoing.get(state) else {
                continue;
            };
            for edge in outgoing {
                if !self.useful.contains(&edge.next) {
                    continue;
                }
                let Some(next) = length.checked_add(edge.width) else {
                    continue;
                };
                let better = distances
                    .get(edge.next)
                    .copied()
                    .flatten()
                    .is_none_or(|old| next < old);
                if better {
                    if let Some(slot) = distances.get_mut(edge.next) {
                        *slot = Some(next);
                    }
                    heap.push((std::cmp::Reverse(next), edge.next));
                }
            }
        }
        None
    }

    fn infinite(&self) -> bool {
        let mut colors = vec![0_u8; self.outgoing.len()];
        self.useful
            .iter()
            .any(|state| self.visit(*state, &mut colors))
    }

    fn visit(&self, state: usize, colors: &mut [u8]) -> bool {
        match colors.get(state) {
            Some(1) => return true,
            Some(2) => return false,
            _ => {}
        }
        if !self.useful.contains(&state) {
            return false;
        }
        if let Some(color) = colors.get_mut(state) {
            *color = 1;
        }
        let cyclic = self
            .outgoing
            .get(state)
            .is_some_and(|outgoing| outgoing.iter().any(|edge| self.visit(edge.next, colors)));
        if let Some(color) = colors.get_mut(state) {
            *color = 2;
        }
        cyclic
    }

    fn topological_order(&self) -> Option<Vec<usize>> {
        let mut indegree = vec![0_u64; self.outgoing.len()];
        for state in &self.useful {
            for edge in self.outgoing.get(*state)? {
                if self.useful.contains(&edge.next) {
                    let degree = indegree.get_mut(edge.next)?;
                    *degree = degree.checked_add(1)?;
                }
            }
        }
        let mut queue: VecDeque<usize> = indegree
            .iter()
            .enumerate()
            .filter(|(index, degree)| self.useful.contains(index) && **degree == 0)
            .map(|(index, _)| index)
            .collect();
        let mut result = Vec::new();
        while let Some(state) = queue.pop_front() {
            result.push(state);
            for edge in self.outgoing.get(state)? {
                if !self.useful.contains(&edge.next) {
                    continue;
                }
                let degree = indegree.get_mut(edge.next)?;
                *degree = degree.checked_sub(1)?;
                if *degree == 0 {
                    queue.push_back(edge.next);
                }
            }
        }
        (result.len() == self.useful.len()).then_some(result)
    }
}

fn weighted_edges(automaton: &Automaton) -> Vec<Vec<Edge>> {
    let widths = utf8_ranges();
    automaton
        .states
        .iter()
        .map(|state| {
            let mut result = Vec::new();
            for (range, next) in &state.edges {
                for width_range in &widths {
                    let Some(part) = range.intersect(*width_range) else {
                        continue;
                    };
                    result.push(Edge {
                        next: *next,
                        width: utf8_width(part.lo),
                        multiplicity: part.len(),
                    });
                }
            }
            result
        })
        .collect()
}

fn reachable_from(start: usize, edges: &[Vec<Edge>]) -> Option<BTreeSet<usize>> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::from([start]);
    while let Some(state) = queue.pop_front() {
        if !seen.insert(state) {
            continue;
        }
        queue.extend(edges.get(state)?.iter().map(|edge| edge.next));
    }
    Some(seen)
}

fn coaccessible(automaton: &Automaton, edges: &[Vec<Edge>]) -> BTreeSet<usize> {
    let mut reverse: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    for (state, outgoing) in edges.iter().enumerate() {
        for edge in outgoing {
            if let Some(previous) = reverse.get_mut(edge.next) {
                previous.push(state);
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut queue: VecDeque<usize> = automaton
        .states
        .iter()
        .enumerate()
        .filter(|(_, state)| state.accepting)
        .map(|(index, _)| index)
        .collect();
    while let Some(state) = queue.pop_front() {
        if !seen.insert(state) {
            continue;
        }
        if let Some(previous) = reverse.get(state) {
            queue.extend(previous.iter().copied());
        }
    }
    seen
}

#[allow(dead_code)]
fn ordered_counts(_: BTreeMap<u64, u128>) {}
