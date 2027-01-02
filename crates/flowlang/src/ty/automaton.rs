//! Bounded regular languages over Unicode scalar values.
//! Private to semantic types until the pattern lane provides its implementation.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ast::RelOp;

use super::text::LangError;

const MAX_POSITIONS: usize = 4_096;
const MAX_STATES: usize = 4_096;
const MAX_SCALAR: u32 = 0x10ffff;
const SURROGATE_LO: u32 = 0xd800;
const SURROGATE_HI: u32 = 0xdfff;

type Result<T> = std::result::Result<T, LangError>;

#[derive(Clone, Debug)]
pub(crate) struct Lang {
    states: Vec<DState>,
}

#[derive(Clone, Debug)]
struct DState {
    accept: bool,
    edges: Vec<(u32, u32, usize)>,
}

#[derive(Clone, Debug, Default)]
struct NState {
    accept: bool,
    epsilon: Vec<usize>,
    edges: Vec<(Vec<(u32, u32)>, usize)>,
}

#[derive(Clone, Debug)]
struct Nfa {
    states: Vec<NState>,
}

#[derive(Clone, Debug)]
enum Node {
    Char(u32),
    Class(bool, Vec<(u32, u32)>),
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat(Box<Node>, u32, Option<u32>),
}

impl Lang {
    pub(crate) fn any() -> Self {
        Self {
            states: vec![DState {
                accept: true,
                edges: all_scalars(0),
            }],
        }
    }

    pub(crate) fn empty() -> Self {
        Self {
            states: vec![DState {
                accept: false,
                edges: all_scalars(0),
            }],
        }
    }

    pub(crate) fn literal(text: &str) -> Result<Self> {
        let mut nfa = Nfa::new();
        let mut current = 0;
        for ch in text.chars() {
            let next = nfa.state()?;
            nfa.edge(current, ch as u32, ch as u32, next)?;
            current = next;
        }
        nfa.state_mut(current)?.accept = true;
        nfa.compile()
    }

    pub(crate) fn parse(text: &str) -> Result<Self> {
        let mut parser = Parser {
            chars: text.chars().collect(),
            at: 0,
        };
        let node = parser.alternation()?;
        if parser.at != parser.chars.len() {
            return Err(LangError::Syntax);
        }
        let mut nfa = Nfa::new();
        let mut budget = 0_usize;
        let (_, end) = nfa.node(&node, &mut budget)?;
        nfa.state_mut(end)?.accept = true;
        nfa.compile()
    }

    /// The regular language selected by a lexicographic Unicode-scalar comparison.
    pub(crate) fn order(op: RelOp, text: &str) -> Result<Self> {
        let literal: Vec<u32> = text.chars().map(|ch| ch as u32).collect();
        if literal
            .len()
            .checked_add(3)
            .is_none_or(|count| count > MAX_STATES)
        {
            return Err(LangError::TooLarge);
        }
        let less = literal.len().checked_add(1).ok_or(LangError::TooLarge)?;
        let greater = literal.len().checked_add(2).ok_or(LangError::TooLarge)?;
        let mut states = vec![
            DState {
                accept: false,
                edges: Vec::new()
            };
            literal.len() + 3
        ];
        for (index, expected) in literal.iter().copied().enumerate() {
            if expected > 0 {
                push_edge(&mut states[index], 0, expected - 1, less);
            }
            push_edge(&mut states[index], expected, expected, index + 1);
            if expected < MAX_SCALAR {
                push_edge(&mut states[index], expected + 1, MAX_SCALAR, greater);
            }
        }
        if let Some(last) = states.get_mut(literal.len()) {
            last.edges = all_scalars(greater);
            last.accept = matches!(op, RelOp::Eq | RelOp::Le | RelOp::Ge);
        }
        if let Some(state) = states.get_mut(less) {
            state.edges = all_scalars(less);
            state.accept = matches!(op, RelOp::Lt | RelOp::Le | RelOp::Ne);
        }
        if let Some(state) = states.get_mut(greater) {
            state.edges = all_scalars(greater);
            state.accept = matches!(op, RelOp::Gt | RelOp::Ge | RelOp::Ne);
        }
        Ok(Self { states })
    }

    /// All texts whose UTF-8 byte length is in the inclusive interval.
    pub(crate) fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self> {
        if hi.is_none() && lo == 0 {
            return Ok(Self::any());
        }
        let cap = hi.unwrap_or(lo);
        let cap_usize = usize::try_from(cap).map_err(|_| LangError::TooLarge)?;
        let count = cap_usize.checked_add(2).ok_or(LangError::TooLarge)?;
        if count > MAX_STATES {
            return Err(LangError::TooLarge);
        }
        let dead = cap_usize.checked_add(1).ok_or(LangError::TooLarge)?;
        let mut states = vec![
            DState {
                accept: false,
                edges: Vec::new()
            };
            count
        ];
        for at in 0..=cap_usize {
            let at_u64 = u64::try_from(at).map_err(|_| LangError::TooLarge)?;
            let accept = at_u64 >= lo && hi.is_none_or(|end| at_u64 <= end);
            if let Some(state) = states.get_mut(at) {
                state.accept = accept;
            }
            for (cost, lo_ch, hi_ch) in UTF8_CLASSES {
                let next = if hi.is_none() && at_u64 >= lo {
                    at
                } else {
                    let end = at_u64.checked_add(cost).ok_or(LangError::TooLarge)?;
                    if hi.is_some_and(|max| end > max) {
                        dead
                    } else if hi.is_none() {
                        usize::try_from(end.min(lo)).map_err(|_| LangError::TooLarge)?
                    } else {
                        usize::try_from(end).map_err(|_| LangError::TooLarge)?
                    }
                };
                if let Some(state) = states.get_mut(at) {
                    push_edge(state, lo_ch, hi_ch, next);
                }
            }
        }
        if let Some(state) = states.get_mut(dead) {
            state.edges = all_scalars(dead);
        }
        Ok(Self { states })
    }

    pub(crate) fn and(&self, other: &Self) -> Result<Self> {
        self.product(other, false)
    }

    pub(crate) fn or(&self, other: &Self) -> Result<Self> {
        self.product(other, true)
    }

    fn product(&self, other: &Self, union: bool) -> Result<Self> {
        let mut states = vec![DState {
            accept: false,
            edges: Vec::new(),
        }];
        let mut ids = BTreeMap::from([((0, 0), 0)]);
        let mut queue = VecDeque::from([(0, 0)]);
        while let Some((left, right)) = queue.pop_front() {
            let (Some(a), Some(b)) = (self.states.get(left), other.states.get(right)) else {
                return Err(LangError::TooLarge);
            };
            let id = ids
                .get(&(left, right))
                .copied()
                .ok_or(LangError::TooLarge)?;
            if let Some(state) = states.get_mut(id) {
                state.accept = if union {
                    a.accept || b.accept
                } else {
                    a.accept && b.accept
                };
            }
            for (lo, hi) in partition_bounds(a, b) {
                let pair = (target(a, lo)?, target(b, lo)?);
                let next = if let Some(next) = ids.get(&pair).copied() {
                    next
                } else {
                    let next = states.len();
                    if next >= MAX_STATES {
                        return Err(LangError::TooLarge);
                    }
                    ids.insert(pair, next);
                    states.push(DState {
                        accept: false,
                        edges: Vec::new(),
                    });
                    queue.push_back(pair);
                    next
                };
                if let Some(state) = states.get_mut(id) {
                    push_edge(state, lo, hi, next);
                }
            }
        }
        Ok(Self { states })
    }

    pub(crate) fn concat(&self, other: &Self) -> Result<Self> {
        let mut nfa = Nfa::from_dfa(self);
        let offset = nfa.states.len();
        let other_nfa = Nfa::from_dfa(other);
        nfa.states.extend(other_nfa.states);
        for index in 0..self.states.len() {
            if self.states.get(index).is_some_and(|state| state.accept) {
                let state = nfa.state_mut(index)?;
                state.accept = false;
                state.epsilon.push(offset);
            }
        }
        for state in nfa.states.iter_mut().skip(offset) {
            for (_, next) in &mut state.edges {
                *next = next.checked_add(offset).ok_or(LangError::TooLarge)?;
            }
            for next in &mut state.epsilon {
                *next = next.checked_add(offset).ok_or(LangError::TooLarge)?;
            }
        }
        nfa.compile()
    }

    pub(crate) fn not(&self) -> Result<Self> {
        let mut result = self.clone();
        for state in &mut result.states {
            state.accept = !state.accept;
        }
        Ok(result)
    }

    pub(crate) fn is_empty(&self) -> Result<bool> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([0]);
        while let Some(at) = queue.pop_front() {
            if !seen.insert(at) {
                continue;
            }
            let state = self.states.get(at).ok_or(LangError::TooLarge)?;
            if state.accept {
                return Ok(false);
            }
            for (_, _, next) in &state.edges {
                queue.push_back(*next);
            }
        }
        Ok(true)
    }

    pub(crate) fn contains(&self, text: &str) -> Result<bool> {
        let mut at = 0;
        for ch in text.chars() {
            let state = self.states.get(at).ok_or(LangError::TooLarge)?;
            at = target(state, ch as u32)?;
        }
        Ok(self.states.get(at).ok_or(LangError::TooLarge)?.accept)
    }

    pub(crate) fn is_subset(&self, other: &Self) -> Result<bool> {
        self.and(&other.not()?)?.is_empty()
    }

    /// Exact minimum and greatest UTF-8 byte lengths, or `None` for an empty language.
    pub(crate) fn byte_lengths(&self) -> Result<Option<(u64, Option<u64>)>> {
        let count = self.states.len();
        if count == 0 || count > MAX_STATES {
            return Err(LangError::TooLarge);
        }
        let reachable = self.reachable_from(0);
        let accepting: BTreeSet<usize> = self
            .states
            .iter()
            .enumerate()
            .filter(|(_, state)| state.accept)
            .map(|(at, _)| at)
            .collect();
        let can_finish = self.reachable_backward(&accepting);
        let relevant: BTreeSet<usize> = reachable.intersection(&can_finish).copied().collect();
        if !relevant.contains(&0) || accepting.is_empty() {
            return Ok(None);
        }
        if self.has_cycle(&relevant) {
            let min = self.extreme_lengths(&relevant, true)?;
            return Ok(Some((min, None)));
        }
        let min = self.extreme_lengths(&relevant, true)?;
        let max = self.extreme_lengths(&relevant, false)?;
        Ok(Some((min, Some(max))))
    }

    /// Number of accepted texts at each UTF-8 byte length for a finite language.
    /// Counts saturate; an empty language returns `None`, as does an infinite one.
    pub(crate) fn byte_length_counts(&self) -> Result<Option<BTreeMap<u64, u64>>> {
        let accepting: BTreeSet<usize> = self
            .states
            .iter()
            .enumerate()
            .filter(|(_, state)| state.accept)
            .map(|(at, _)| at)
            .collect();
        let relevant: BTreeSet<usize> = self
            .reachable_from(0)
            .intersection(&self.reachable_backward(&accepting))
            .copied()
            .collect();
        if !relevant.contains(&0) {
            return Ok(None);
        }
        if self.has_cycle(&relevant) {
            return Ok(None);
        }
        let mut indegree = BTreeMap::new();
        for at in &relevant {
            indegree.insert(*at, 0_u64);
            let Some(state) = self.states.get(*at) else {
                return Err(LangError::TooLarge);
            };
            for (_, _, next) in &state.edges {
                if relevant.contains(next) {
                    let Some(degree) = indegree.get_mut(next) else {
                        return Err(LangError::TooLarge);
                    };
                    *degree = degree.saturating_add(1);
                }
            }
        }
        let mut queue: VecDeque<usize> = indegree
            .iter()
            .filter(|(_, degree)| **degree == 0)
            .map(|(at, _)| *at)
            .collect();
        let mut order = Vec::with_capacity(relevant.len());
        while let Some(at) = queue.pop_front() {
            order.push(at);
            let Some(state) = self.states.get(at) else {
                return Err(LangError::TooLarge);
            };
            for (_, _, next) in &state.edges {
                if !relevant.contains(next) {
                    continue;
                }
                let Some(degree) = indegree.get_mut(next) else {
                    return Err(LangError::TooLarge);
                };
                *degree = degree.saturating_sub(1);
                if *degree == 0 {
                    queue.push_back(*next);
                }
            }
        }
        if order.len() != relevant.len() {
            return Err(LangError::TooLarge);
        }
        let mut counts: Vec<BTreeMap<u64, u64>> =
            (0..self.states.len()).map(|_| BTreeMap::new()).collect();
        counts[0].insert(0, 1);
        let mut result = BTreeMap::<u64, u64>::new();
        for at in order {
            let Some(state) = self.states.get(at) else {
                return Err(LangError::TooLarge);
            };
            let paths = counts.get(at).cloned().ok_or(LangError::TooLarge)?;
            if state.accept {
                for (len, count) in &paths {
                    let entry = result.entry(*len).or_insert(0);
                    *entry = entry.saturating_add(*count);
                }
            }
            for (lo, hi, next) in &state.edges {
                if !relevant.contains(next) {
                    continue;
                }
                for (cost, class_lo, class_hi) in UTF8_CLASSES {
                    let lo = (*lo).max(class_lo);
                    let hi = (*hi).min(class_hi);
                    if lo > hi {
                        continue;
                    }
                    let scalars = u64::from(hi)
                        .checked_sub(u64::from(lo))
                        .and_then(|n| n.checked_add(1))
                        .ok_or(LangError::TooLarge)?;
                    let Some(next_counts) = counts.get_mut(*next) else {
                        return Err(LangError::TooLarge);
                    };
                    for (len, count) in &paths {
                        let len = len.checked_add(cost).ok_or(LangError::TooLarge)?;
                        let add = count.saturating_mul(scalars);
                        let entry = next_counts.entry(len).or_insert(0);
                        *entry = entry.saturating_add(add);
                    }
                }
            }
        }
        Ok(Some(result))
    }

    fn extreme_lengths(&self, relevant: &BTreeSet<usize>, minimum: bool) -> Result<u64> {
        let mut distances: Vec<Option<u64>> = vec![None; self.states.len()];
        if let Some(slot) = distances.get_mut(0) {
            *slot = Some(0);
        }
        for _ in 1..self.states.len() {
            let old = distances.clone();
            for at in relevant {
                let Some(state) = self.states.get(*at) else {
                    continue;
                };
                let Some(base) = old.get(*at).copied().flatten() else {
                    continue;
                };
                for (lo, hi, next) in &state.edges {
                    if !relevant.contains(next) {
                        continue;
                    }
                    for (cost, cost_lo, cost_hi) in UTF8_CLASSES {
                        let a = (*lo).max(cost_lo);
                        let b = (*hi).min(cost_hi);
                        if a > b {
                            continue;
                        }
                        let value = base.checked_add(cost).ok_or(LangError::TooLarge)?;
                        if let Some(slot) = distances.get_mut(*next) {
                            *slot = Some(match *slot {
                                None => value,
                                Some(old_value) if minimum => old_value.min(value),
                                Some(old_value) => old_value.max(value),
                            });
                        }
                    }
                }
            }
        }
        let mut result: Option<u64> = None;
        for at in relevant {
            if !self.states.get(*at).is_some_and(|state| state.accept) {
                continue;
            }
            if let Some(value) = distances.get(*at).copied().flatten() {
                result = Some(match result {
                    None => value,
                    Some(old) if minimum => old.min(value),
                    Some(old) => old.max(value),
                });
            }
        }
        result.ok_or(LangError::TooLarge)
    }

    fn reachable_from(&self, start: usize) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            if !seen.insert(at) {
                continue;
            }
            if let Some(state) = self.states.get(at) {
                for (_, _, next) in &state.edges {
                    queue.push_back(*next);
                }
            }
        }
        seen
    }

    fn reachable_backward(&self, starts: &BTreeSet<usize>) -> BTreeSet<usize> {
        let mut reverse = vec![Vec::new(); self.states.len()];
        for (at, state) in self.states.iter().enumerate() {
            for (_, _, next) in &state.edges {
                if let Some(edges) = reverse.get_mut(*next) {
                    edges.push(at);
                }
            }
        }
        let mut seen = BTreeSet::new();
        let mut queue: VecDeque<usize> = starts.iter().copied().collect();
        while let Some(at) = queue.pop_front() {
            if !seen.insert(at) {
                continue;
            }
            if let Some(edges) = reverse.get(at) {
                for next in edges {
                    queue.push_back(*next);
                }
            }
        }
        seen
    }

    fn has_cycle(&self, relevant: &BTreeSet<usize>) -> bool {
        fn visit(lang: &Lang, at: usize, relevant: &BTreeSet<usize>, marks: &mut [u8]) -> bool {
            let Some(mark) = marks.get_mut(at) else {
                return false;
            };
            if *mark == 1 {
                return true;
            }
            if *mark == 2 {
                return false;
            }
            *mark = 1;
            if let Some(state) = lang.states.get(at) {
                for (_, _, next) in &state.edges {
                    if relevant.contains(next) && visit(lang, *next, relevant, marks) {
                        return true;
                    }
                }
            }
            if let Some(mark) = marks.get_mut(at) {
                *mark = 2;
            }
            false
        }
        let mut marks = vec![0; self.states.len()];
        relevant
            .iter()
            .any(|at| visit(self, *at, relevant, &mut marks))
    }
}

const UTF8_CLASSES: [(u64, u32, u32); 4] = [
    (1, 0, 0x7f),
    (2, 0x80, 0x7ff),
    (3, 0x800, 0xffff),
    (4, 0x10000, MAX_SCALAR),
];

fn all_scalars(target: usize) -> Vec<(u32, u32, usize)> {
    vec![
        (0, SURROGATE_LO - 1, target),
        (SURROGATE_HI + 1, MAX_SCALAR, target),
    ]
}

fn target(state: &DState, ch: u32) -> Result<usize> {
    state
        .edges
        .iter()
        .find(|(lo, hi, _)| *lo <= ch && ch <= *hi)
        .map(|(_, _, next)| *next)
        .ok_or(LangError::TooLarge)
}

fn push_edge(state: &mut DState, lo: u32, hi: u32, next: usize) {
    if lo > hi {
        return;
    }
    if lo < SURROGATE_LO && hi >= SURROGATE_LO {
        push_edge(state, lo, SURROGATE_LO - 1, next);
        push_edge(state, SURROGATE_HI + 1, hi, next);
        return;
    }
    if lo >= SURROGATE_LO && lo <= SURROGATE_HI {
        push_edge(state, SURROGATE_HI + 1, hi, next);
        return;
    }
    if let Some(last) = state.edges.last_mut() {
        if last.2 == next && last.1.checked_add(1) == Some(lo) {
            last.1 = hi;
            return;
        }
    }
    state.edges.push((lo, hi, next));
}

fn partition_bounds(a: &DState, b: &DState) -> Vec<(u32, u32)> {
    let mut points = BTreeSet::from([0, SURROGATE_LO, SURROGATE_HI + 1, MAX_SCALAR + 1]);
    for state in [a, b] {
        for (lo, hi, _) in &state.edges {
            points.insert(*lo);
            points.insert(hi.saturating_add(1));
        }
    }
    intervals(&points)
}

fn intervals(points: &BTreeSet<u32>) -> Vec<(u32, u32)> {
    let points: Vec<u32> = points.iter().copied().collect();
    points
        .windows(2)
        .filter_map(|pair| {
            let lo = *pair.first()?;
            let hi = pair.get(1)?.checked_sub(1)?;
            (lo <= hi && (hi < SURROGATE_LO || lo > SURROGATE_HI)).then_some((lo, hi))
        })
        .collect()
}

impl Nfa {
    fn new() -> Self {
        Self {
            states: vec![NState::default()],
        }
    }

    fn from_dfa(dfa: &Lang) -> Self {
        Self {
            states: dfa
                .states
                .iter()
                .map(|state| NState {
                    accept: state.accept,
                    epsilon: Vec::new(),
                    edges: state
                        .edges
                        .iter()
                        .map(|(lo, hi, next)| (vec![(*lo, *hi)], *next))
                        .collect(),
                })
                .collect(),
        }
    }

    fn state(&mut self) -> Result<usize> {
        let at = self.states.len();
        if at >= MAX_STATES.saturating_mul(4) {
            return Err(LangError::TooLarge);
        }
        self.states.push(NState::default());
        Ok(at)
    }

    fn state_mut(&mut self, at: usize) -> Result<&mut NState> {
        self.states.get_mut(at).ok_or(LangError::TooLarge)
    }

    fn edge(&mut self, from: usize, lo: u32, hi: u32, to: usize) -> Result<()> {
        self.state_mut(from)?.edges.push((vec![(lo, hi)], to));
        Ok(())
    }

    fn node(&mut self, node: &Node, budget: &mut usize) -> Result<(usize, usize)> {
        match node {
            Node::Char(ch) => {
                self.position(budget)?;
                let start = self.state()?;
                let end = self.state()?;
                self.edge(start, *ch, *ch, end)?;
                Ok((start, end))
            }
            Node::Class(negated, ranges) => {
                self.position(budget)?;
                let ranges = if *negated {
                    complement_ranges(ranges)
                } else {
                    normalize_ranges(ranges.clone())
                };
                let start = self.state()?;
                let end = self.state()?;
                self.state_mut(start)?.edges.push((ranges, end));
                Ok((start, end))
            }
            Node::Concat(nodes) => {
                let start = self.state()?;
                let mut current = start;
                for node in nodes {
                    let (next, end) = self.node(node, budget)?;
                    self.state_mut(current)?.epsilon.push(next);
                    current = end;
                }
                Ok((start, current))
            }
            Node::Alt(nodes) => {
                let start = self.state()?;
                let end = self.state()?;
                for node in nodes {
                    let (next, next_end) = self.node(node, budget)?;
                    self.state_mut(start)?.epsilon.push(next);
                    self.state_mut(next_end)?.epsilon.push(end);
                }
                Ok((start, end))
            }
            Node::Repeat(node, min, max) => {
                let start = self.state()?;
                let end = self.state()?;
                let mut current = start;
                for _ in 0..*min {
                    let (next, next_end) = self.node(node, budget)?;
                    self.state_mut(current)?.epsilon.push(next);
                    current = next_end;
                }
                match max {
                    None => {
                        let (next, next_end) = self.node(node, budget)?;
                        self.state_mut(current)?.epsilon.extend([next, end]);
                        self.state_mut(next_end)?.epsilon.extend([next, end]);
                    }
                    Some(max) => {
                        for _ in *min..*max {
                            let (next, next_end) = self.node(node, budget)?;
                            self.state_mut(current)?.epsilon.extend([next, end]);
                            current = next_end;
                        }
                        self.state_mut(current)?.epsilon.push(end);
                    }
                }
                Ok((start, end))
            }
        }
    }

    fn position(&self, budget: &mut usize) -> Result<()> {
        *budget = budget.checked_add(1).ok_or(LangError::TooLarge)?;
        if *budget > MAX_POSITIONS {
            return Err(LangError::Syntax);
        }
        Ok(())
    }

    fn compile(self) -> Result<Lang> {
        let closures: Vec<BTreeSet<usize>> =
            (0..self.states.len()).map(|at| self.closure(at)).collect();
        let start = closures.first().cloned().ok_or(LangError::TooLarge)?;
        let mut ids = BTreeMap::from([(start.clone(), 0)]);
        let mut queue = VecDeque::from([start]);
        let mut states = vec![DState {
            accept: false,
            edges: Vec::new(),
        }];
        while let Some(set) = queue.pop_front() {
            let id = ids.get(&set).copied().ok_or(LangError::TooLarge)?;
            let accept = set
                .iter()
                .any(|at| self.states.get(*at).is_some_and(|state| state.accept));
            if let Some(state) = states.get_mut(id) {
                state.accept = accept;
            }
            let mut points = BTreeSet::from([0, SURROGATE_LO, SURROGATE_HI + 1, MAX_SCALAR + 1]);
            for at in &set {
                if let Some(state) = self.states.get(*at) {
                    for (ranges, _) in &state.edges {
                        for (lo, hi) in ranges {
                            points.insert(*lo);
                            points.insert(hi.saturating_add(1));
                        }
                    }
                }
            }
            for (lo, hi) in intervals(&points) {
                let mut next_set = BTreeSet::new();
                for at in &set {
                    let Some(state) = self.states.get(*at) else {
                        continue;
                    };
                    for (ranges, next) in &state.edges {
                        if ranges.iter().any(|(a, b)| *a <= lo && hi <= *b) {
                            if let Some(closure) = closures.get(*next) {
                                next_set.extend(closure.iter().copied());
                            }
                        }
                    }
                }
                let next = if let Some(next) = ids.get(&next_set).copied() {
                    next
                } else {
                    let next = states.len();
                    if next >= MAX_STATES {
                        return Err(LangError::TooLarge);
                    }
                    ids.insert(next_set.clone(), next);
                    states.push(DState {
                        accept: false,
                        edges: Vec::new(),
                    });
                    queue.push_back(next_set);
                    next
                };
                if let Some(state) = states.get_mut(id) {
                    push_edge(state, lo, hi, next);
                }
            }
        }
        Ok(Lang { states })
    }

    fn closure(&self, start: usize) -> BTreeSet<usize> {
        let mut result = BTreeSet::new();
        let mut queue = VecDeque::from([start]);
        while let Some(at) = queue.pop_front() {
            if !result.insert(at) {
                continue;
            }
            if let Some(state) = self.states.get(at) {
                for next in &state.epsilon {
                    queue.push_back(*next);
                }
            }
        }
        result
    }
}

fn normalize_ranges(mut ranges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    ranges.retain(|(lo, hi)| lo <= hi);
    ranges.sort_unstable();
    let mut result: Vec<(u32, u32)> = Vec::new();
    for (lo, hi) in ranges {
        if let Some(last) = result.last_mut() {
            if lo <= last.1.saturating_add(1) {
                last.1 = last.1.max(hi);
                continue;
            }
        }
        result.push((lo, hi));
    }
    result
}

fn complement_ranges(ranges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let ranges = normalize_ranges(ranges.to_vec());
    let mut result = Vec::new();
    let mut next = 0;
    for (lo, hi) in ranges {
        if next < lo {
            result.push((next, lo - 1));
        }
        next = hi.saturating_add(1);
    }
    if next <= MAX_SCALAR {
        result.push((next, MAX_SCALAR));
    }
    let mut scalars = Vec::new();
    for (lo, hi) in result {
        if lo < SURROGATE_LO {
            scalars.push((lo, hi.min(SURROGATE_LO - 1)));
        }
        if hi > SURROGATE_HI {
            scalars.push((lo.max(SURROGATE_HI + 1), hi));
        }
    }
    scalars.into_iter().filter(|(lo, hi)| lo <= hi).collect()
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn alternation(&mut self) -> Result<Node> {
        let mut nodes = vec![self.branch()?];
        while self.peek() == Some('|') {
            self.take();
            nodes.push(self.branch()?);
        }
        Ok(if nodes.len() == 1 {
            nodes.pop().ok_or(LangError::Syntax)?
        } else {
            Node::Alt(nodes)
        })
    }

    fn branch(&mut self) -> Result<Node> {
        let mut nodes = Vec::new();
        while self.peek().is_some_and(|ch| ch != '|' && ch != ')') {
            nodes.push(self.piece()?);
        }
        Ok(Node::Concat(nodes))
    }

    fn piece(&mut self) -> Result<Node> {
        let mut node = self.atom()?;
        match self.peek() {
            Some('*') => {
                self.take();
                node = Node::Repeat(Box::new(node), 0, None);
            }
            Some('+') => {
                self.take();
                node = Node::Repeat(Box::new(node), 1, None);
            }
            Some('?') => {
                self.take();
                node = Node::Repeat(Box::new(node), 0, Some(1));
            }
            Some('{') => {
                self.take();
                let min = self.number()?;
                let max = match self.peek() {
                    Some('}') => Some(min),
                    Some(',') => {
                        self.take();
                        if self.peek() == Some('}') {
                            None
                        } else {
                            Some(self.number()?)
                        }
                    }
                    _ => return Err(LangError::Syntax),
                };
                if self.take() != Some('}')
                    || min > 1_000
                    || max.is_some_and(|max| max > 1_000 || max < min)
                {
                    return Err(LangError::Syntax);
                }
                node = Node::Repeat(Box::new(node), min, max);
            }
            _ => {}
        }
        if matches!(self.peek(), Some('*' | '+' | '?' | '{')) {
            return Err(LangError::Syntax);
        }
        Ok(node)
    }

    fn atom(&mut self) -> Result<Node> {
        match self.take() {
            Some('.') => Ok(Node::Class(
                false,
                vec![(0, SURROGATE_LO - 1), (SURROGATE_HI + 1, MAX_SCALAR)],
            )),
            Some('(') => {
                let node = self.alternation()?;
                if self.take() != Some(')') {
                    return Err(LangError::Syntax);
                }
                Ok(node)
            }
            Some('[') => self.class(),
            Some('\\') => {
                let ranges = self.escape()?;
                if ranges.len() == 1 && ranges.first().is_some_and(|(lo, hi)| lo == hi) {
                    Ok(Node::Char(ranges.first().map_or(0, |(lo, _)| *lo)))
                } else {
                    Ok(Node::Class(false, ranges))
                }
            }
            Some('*' | '+' | '?' | '{' | '}' | ')' | ']' | '|') => Err(LangError::Syntax),
            Some(ch) => Ok(Node::Char(ch as u32)),
            None => Err(LangError::Syntax),
        }
    }

    fn class(&mut self) -> Result<Node> {
        let negated = if self.peek() == Some('^') {
            self.take();
            true
        } else {
            false
        };
        let mut ranges = Vec::new();
        if self.peek() == Some(']') {
            return Err(LangError::Syntax);
        }
        loop {
            match self.peek() {
                None => return Err(LangError::Syntax),
                Some(']') => {
                    self.take();
                    break;
                }
                _ => {}
            }
            let start = self.class_char()?;
            if self.peek() == Some('-') {
                self.take();
                let end = self.class_char()?;
                if start.len() != 1 || end.len() != 1 {
                    return Err(LangError::Syntax);
                }
                let (Some((lo, _)), Some((hi, _))) = (start.first(), end.first()) else {
                    return Err(LangError::Syntax);
                };
                if lo > hi {
                    return Err(LangError::Syntax);
                }
                ranges.push((*lo, *hi));
            } else {
                ranges.extend(start);
            }
        }
        Ok(Node::Class(negated, ranges))
    }

    fn class_char(&mut self) -> Result<Vec<(u32, u32)>> {
        match self.take() {
            Some('\\') => self.escape(),
            Some(']' | '[' | '^' | '-') => Err(LangError::Syntax),
            Some(ch) => Ok(vec![(ch as u32, ch as u32)]),
            None => Err(LangError::Syntax),
        }
    }

    fn escape(&mut self) -> Result<Vec<(u32, u32)>> {
        let ch = self.take().ok_or(LangError::Syntax)?;
        match ch {
            'd' => Ok(vec![(u32::from(b'0'), u32::from(b'9'))]),
            'w' => Ok(vec![
                (u32::from(b'0'), u32::from(b'9')),
                (u32::from(b'A'), u32::from(b'Z')),
                (u32::from(b'_'), u32::from(b'_')),
                (u32::from(b'a'), u32::from(b'z')),
            ]),
            's' => Ok([' ', '\t', '\n', '\r']
                .into_iter()
                .map(|ch| (ch as u32, ch as u32))
                .collect()),
            '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '-' => {
                Ok(vec![(ch as u32, ch as u32)])
            }
            _ => Err(LangError::Syntax),
        }
    }

    fn number(&mut self) -> Result<u32> {
        let start = self.at;
        let mut value = 0_u32;
        while let Some(ch) = self.peek() {
            let Some(digit) = ch.to_digit(10) else { break };
            self.take();
            value = value
                .checked_mul(10)
                .and_then(|value| value.checked_add(digit))
                .ok_or(LangError::Syntax)?;
        }
        if self.at == start {
            Err(LangError::Syntax)
        } else {
            Ok(value)
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn take(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.at = self.at.checked_add(1)?;
        Some(ch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_membership_and_inclusion() {
        let lang = Lang::parse("a[0-9]{2,}")
            .map_err(|_| ())
            .unwrap_or_else(|_| Lang::empty());
        assert!(lang.contains("a12").unwrap_or(false));
        assert!(!lang.contains("a1").unwrap_or(true));
        assert!(
            Lang::literal("a12")
                .ok()
                .is_some_and(|lit| lit.is_subset(&lang).unwrap_or(false))
        );
    }

    #[test]
    fn complement_includes_previously_undefined_transitions() {
        let literal = Lang::literal("a").unwrap_or_else(|_| Lang::empty());
        let not = literal.not().unwrap_or_else(|_| Lang::empty());
        assert!(not.contains("b").unwrap_or(false));
        assert!(not.contains("").unwrap_or(false));
        assert!(!not.contains("a").unwrap_or(true));
    }

    #[test]
    fn ordering_is_lexicographic_by_scalar() {
        let less = Lang::order(RelOp::Lt, "ab").unwrap_or_else(|_| Lang::empty());
        assert!(less.contains("aa").unwrap_or(false));
        assert!(less.contains("a").unwrap_or(false));
        assert!(!less.contains("ab").unwrap_or(true));
        assert!(!less.contains("abc").unwrap_or(true));
    }

    #[test]
    fn byte_lengths_account_for_utf8() {
        assert_eq!(Lang::any().byte_lengths().ok(), Some(Some((0, None))));
        assert_eq!(
            Lang::literal("é")
                .ok()
                .and_then(|lang| lang.byte_lengths().ok()),
            Some(Some((2, Some(2))))
        );
        let one_or_two = Lang::byte_len(1, Some(2)).unwrap_or_else(|_| Lang::empty());
        assert!(one_or_two.contains("a").unwrap_or(false));
        assert!(one_or_two.contains("é").unwrap_or(false));
        assert!(!one_or_two.contains("😀").unwrap_or(true));
    }
}
