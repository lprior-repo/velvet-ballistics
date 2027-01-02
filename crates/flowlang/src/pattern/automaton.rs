//! Deterministic automata over a complete, disjoint Unicode scalar alphabet.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::parser::Ast;
use super::range::{
    CharRange, MAX_SCALAR, normalize, partition, scalar_interval, utf8_ranges, utf8_width,
};
use super::{LangError, RelOp};

pub(super) const MAX_STATES: usize = 4_096;
const MAX_NFA_STATES: usize = 32_768;

#[derive(Clone, Debug)]
pub(super) struct Automaton {
    pub states: Vec<State>,
    pub start: usize,
}

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    pub accepting: bool,
    pub edges: Vec<(CharRange, usize)>,
}

impl Automaton {
    pub(super) fn empty() -> Self {
        Self::from_parts(vec![State::default()], 0)
    }

    pub(super) fn epsilon() -> Self {
        Self::from_parts(
            vec![State {
                accepting: true,
                edges: Vec::new(),
            }],
            0,
        )
    }

    pub(super) fn any() -> Self {
        let edges = utf8_ranges().into_iter().map(|range| (range, 0)).collect();
        Self {
            states: vec![State {
                accepting: true,
                edges,
            }],
            start: 0,
        }
    }

    pub(super) fn literal(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut states = Vec::with_capacity(chars.len().saturating_add(1));
        for (index, c) in chars.iter().enumerate() {
            let Some(next) = index.checked_add(1) else {
                return Self::empty();
            };
            states.push(State {
                accepting: false,
                edges: vec![(CharRange::singleton(*c), next)],
            });
        }
        states.push(State {
            accepting: true,
            edges: Vec::new(),
        });
        Self::from_parts(states, 0)
    }

    /// Lexicographic order by Unicode scalar value, including proper prefixes.
    pub(super) fn order(operator: RelOp, text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let prefix_count = chars.len().saturating_add(1);
        let less = prefix_count;
        let greater = less.saturating_add(1);
        let dead = greater.saturating_add(1);
        let mut states = vec![State::default(); dead.saturating_add(1)];
        for (index, state) in states.iter_mut().enumerate() {
            state.accepting = if index == less {
                matches!(operator, RelOp::Lt | RelOp::Le | RelOp::Ne)
            } else if index == greater {
                matches!(operator, RelOp::Gt | RelOp::Ge | RelOp::Ne)
            } else if index < chars.len() {
                matches!(operator, RelOp::Lt | RelOp::Le | RelOp::Ne)
            } else if index == chars.len() {
                matches!(operator, RelOp::Eq | RelOp::Le | RelOp::Ge)
            } else {
                false
            };
        }
        for (index, c) in chars.iter().enumerate() {
            let value = u32::from(*c);
            let mut edges = Vec::new();
            if let Some(next) = index.checked_add(1) {
                for range in
                    scalar_interval(0, value.checked_sub(1).unwrap_or(0)).unwrap_or_default()
                {
                    if value > 0 {
                        edges.push((range, less));
                    }
                }
                edges.push((CharRange::singleton(*c), next));
                if let Some(lo) = value.checked_add(1) {
                    edges.extend(
                        scalar_interval(lo, MAX_SCALAR)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|range| (range, greater)),
                    );
                }
            }
            if let Some(state) = states.get_mut(index) {
                state.edges = edges;
            }
        }
        if let Some(state) = states.get_mut(chars.len()) {
            state.edges = utf8_ranges()
                .into_iter()
                .map(|range| (range, greater))
                .collect();
        }
        for sink in [less, greater, dead] {
            if let Some(state) = states.get_mut(sink) {
                state.edges = utf8_ranges()
                    .into_iter()
                    .map(|range| (range, sink))
                    .collect();
            }
        }
        Self::from_parts(states, 0)
    }

    pub(super) fn from_ast(ast: &Ast) -> Result<Self, LangError> {
        Nfa::from_ast(ast)?.to_dfa()
    }

    pub(super) fn concatenate(&self, other: &Self) -> Result<Self, LangError> {
        let mut nfa = Nfa::new();
        let left = nfa.copy_dfa(self)?;
        let right = nfa.copy_dfa(other)?;
        for accepting in left.accepting {
            if let Some(state) = nfa.states.get_mut(accepting) {
                state.epsilon.push(right.start);
            }
        }
        nfa.start = left.start;
        nfa.accepting = right.accepting;
        nfa.to_dfa()
    }

    pub(super) fn unite(&self, other: &Self) -> Result<Self, LangError> {
        self.product(other, |a, b| a || b)
    }

    pub(super) fn intersect(&self, other: &Self) -> Result<Self, LangError> {
        self.product(other, |a, b| a && b)
    }

    pub(super) fn complement(&self) -> Result<Self, LangError> {
        let mut result = self.clone();
        for state in &mut result.states {
            state.accepting = !state.accepting;
        }
        Ok(result)
    }

    pub(super) fn contains(&self, text: &str) -> bool {
        let mut state = self.start;
        for c in text.chars() {
            let value = u32::from(c);
            let Some(next) = self.states.get(state).and_then(|current| {
                current
                    .edges
                    .iter()
                    .find_map(|(range, next)| range.contains(value).then_some(*next))
            }) else {
                return false;
            };
            state = next;
        }
        self.states
            .get(state)
            .is_some_and(|current| current.accepting)
    }

    pub(super) fn is_empty(&self) -> bool {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::from([self.start]);
        while let Some(index) = queue.pop_front() {
            if !seen.insert(index) {
                continue;
            }
            let Some(state) = self.states.get(index) else {
                continue;
            };
            if state.accepting {
                return false;
            }
            queue.extend(state.edges.iter().map(|(_, next)| *next));
        }
        true
    }

    pub(super) fn is_subset(&self, other: &Self) -> Result<bool, LangError> {
        Ok(self.intersect(&other.complement()?)?.is_empty())
    }

    fn product(
        &self,
        other: &Self,
        accepting: impl Fn(bool, bool) -> bool,
    ) -> Result<Self, LangError> {
        let alphabet = partition(
            &self
                .states
                .iter()
                .chain(other.states.iter())
                .flat_map(|state| state.edges.iter().map(|(range, _)| *range))
                .collect::<Vec<_>>(),
        );
        let mut ids = BTreeMap::from([((self.start, other.start), 0_usize)]);
        let mut queue = VecDeque::from([(self.start, other.start)]);
        let mut states = Vec::new();
        while let Some(pair) = queue.pop_front() {
            let a = self.states.get(pair.0).ok_or(LangError::TooLarge)?;
            let b = other.states.get(pair.1).ok_or(LangError::TooLarge)?;
            let mut state = State {
                accepting: accepting(a.accepting, b.accepting),
                edges: Vec::new(),
            };
            for range in &alphabet {
                let next = (next_state(a, *range)?, next_state(b, *range)?);
                let next_id = if let Some(existing) = ids.get(&next) {
                    *existing
                } else {
                    let new_id = ids.len();
                    if new_id >= MAX_STATES {
                        return Err(LangError::TooLarge);
                    }
                    ids.insert(next, new_id);
                    queue.push_back(next);
                    new_id
                };
                state.edges.push((*range, next_id));
            }
            states.push(state);
        }
        Ok(Self { states, start: 0 })
    }

    /// Build the UTF-8 length language with one byte counter. The sink is
    /// accepting for an unbounded upper endpoint, and nonaccepting otherwise.
    pub(super) fn byte_len(lo: u64, hi: Option<u64>) -> Result<Self, LangError> {
        if hi.is_some_and(|hi| hi < lo) {
            return Ok(Self::empty());
        }
        let needed = match hi {
            Some(hi) => usize::try_from(hi).map_err(|_| LangError::TooLarge)?,
            None => usize::try_from(lo).map_err(|_| LangError::TooLarge)?,
        };
        let sink = needed.checked_add(1).ok_or(LangError::TooLarge)?;
        if sink >= MAX_STATES {
            return Err(LangError::TooLarge);
        }
        let alphabet = utf8_ranges();
        let mut states = Vec::new();
        for used in 0..=needed {
            let mut edges = Vec::new();
            for width_range in &alphabet {
                let width = utf8_width(width_range.lo);
                let next = used
                    .checked_add(width as usize)
                    .ok_or(LangError::TooLarge)?;
                let next = match hi {
                    Some(_) if next > needed => sink,
                    None if next >= lo as usize => sink,
                    _ => next.min(sink),
                };
                edges.push((*width_range, next));
            }
            let accepting = used >= lo as usize && hi.is_none_or(|hi| used <= hi as usize);
            states.push(State { accepting, edges });
        }
        let accepting = hi.is_none();
        states.push(State {
            accepting,
            edges: alphabet.into_iter().map(|range| (range, sink)).collect(),
        });
        Ok(Self { states, start: 0 })
    }

    /// Add missing transitions and one explicit dead state. Direct constructors
    /// are infallible; parsed and algebraic constructions enforce MAX_STATES.
    fn from_parts(states: Vec<State>, start: usize) -> Self {
        let ranges: Vec<CharRange> = states
            .iter()
            .flat_map(|state| state.edges.iter().map(|(range, _)| *range))
            .collect();
        let alphabet = partition(&ranges);
        let dead = states.len();
        let needs_dead = states.iter().any(|state| {
            alphabet.iter().any(|range| {
                !state
                    .edges
                    .iter()
                    .any(|(candidate, _)| candidate.contains(range.lo))
            })
        });
        let mut result = states;
        for state in &mut result {
            let old = state.edges.clone();
            state.edges = alphabet
                .iter()
                .map(|range| {
                    let next = old
                        .iter()
                        .find(|(candidate, _)| candidate.contains(range.lo))
                        .map_or(dead, |(_, next)| *next);
                    (*range, next)
                })
                .collect();
        }
        if needs_dead {
            result.push(State {
                accepting: false,
                edges: alphabet.into_iter().map(|range| (range, dead)).collect(),
            });
        }
        Self {
            states: result,
            start,
        }
    }
}

fn next_state(state: &State, range: CharRange) -> Result<usize, LangError> {
    state
        .edges
        .iter()
        .find_map(|(candidate, next)| candidate.contains(range.lo).then_some(*next))
        .ok_or(LangError::TooLarge)
}

#[derive(Clone)]
struct NfaState {
    edges: Vec<(CharRange, usize)>,
    epsilon: Vec<usize>,
}

struct NfaCopy {
    start: usize,
    accepting: BTreeSet<usize>,
}

struct Nfa {
    states: Vec<NfaState>,
    start: usize,
    accepting: BTreeSet<usize>,
}

impl Nfa {
    fn new() -> Self {
        Self {
            states: Vec::new(),
            start: 0,
            accepting: BTreeSet::new(),
        }
    }

    fn push(&mut self) -> Result<usize, LangError> {
        if self.states.len() >= MAX_NFA_STATES {
            return Err(LangError::TooLarge);
        }
        let id = self.states.len();
        self.states.push(NfaState {
            edges: Vec::new(),
            epsilon: Vec::new(),
        });
        Ok(id)
    }

    fn chars(ranges: Vec<CharRange>) -> Result<Self, LangError> {
        let mut nfa = Self::new();
        let start = nfa.push()?;
        let accepting = nfa.push()?;
        if let Some(state) = nfa.states.get_mut(start) {
            state.edges = normalize(ranges)
                .into_iter()
                .map(|range| (range, accepting))
                .collect();
        }
        nfa.start = start;
        nfa.accepting = BTreeSet::from([accepting]);
        Ok(nfa)
    }

    fn epsilon() -> Result<Self, LangError> {
        let mut nfa = Self::new();
        let state = nfa.push()?;
        nfa.start = state;
        nfa.accepting = BTreeSet::from([state]);
        Ok(nfa)
    }

    fn from_ast(ast: &Ast) -> Result<Self, LangError> {
        match ast {
            Ast::Empty => Self::epsilon(),
            Ast::Chars(ranges) => Self::chars(ranges.clone()),
            Ast::Cat(nodes) => {
                let mut result = Self::epsilon()?;
                for node in nodes {
                    result = result.concatenate_nfa(&Self::from_ast(node)?)?;
                }
                Ok(result)
            }
            Ast::Alt(nodes) => {
                let mut nfa = Self::new();
                let start = nfa.push()?;
                let accepting = nfa.push()?;
                for node in nodes {
                    let copy = nfa.copy_nfa(&Self::from_ast(node)?)?;
                    if let Some(state) = nfa.states.get_mut(start) {
                        state.epsilon.push(copy.start);
                    }
                    for end in copy.accepting {
                        if let Some(state) = nfa.states.get_mut(end) {
                            state.epsilon.push(accepting);
                        }
                    }
                }
                nfa.start = start;
                nfa.accepting = BTreeSet::from([accepting]);
                Ok(nfa)
            }
            Ast::Repeat { node, min, max } => {
                let unit = Self::from_ast(node)?;
                let mut nfa = Self::new();
                let start = nfa.push()?;
                let mut previous = BTreeSet::from([start]);
                for _ in 0..*min {
                    let copy = nfa.copy_nfa(&unit)?;
                    link(&mut nfa, &previous, copy.start)?;
                    previous = copy.accepting;
                }
                match max {
                    None => {
                        let copy = nfa.copy_nfa(&unit)?;
                        let end = nfa.push()?;
                        link(&mut nfa, &previous, copy.start)?;
                        link(&mut nfa, &previous, end)?;
                        link(&mut nfa, &copy.accepting, copy.start)?;
                        link(&mut nfa, &copy.accepting, end)?;
                        previous = BTreeSet::from([end]);
                    }
                    Some(max) => {
                        for _ in *min..*max {
                            let copy = nfa.copy_nfa(&unit)?;
                            let end = nfa.push()?;
                            link(&mut nfa, &previous, copy.start)?;
                            link(&mut nfa, &previous, end)?;
                            link(&mut nfa, &copy.accepting, end)?;
                            previous = BTreeSet::from([end]);
                        }
                    }
                }
                nfa.start = start;
                nfa.accepting = previous;
                Ok(nfa)
            }
        }
    }

    fn concatenate_nfa(mut self, other: &Self) -> Result<Self, LangError> {
        let right = self.copy_nfa(other)?;
        let accepting = std::mem::take(&mut self.accepting);
        link(&mut self, &accepting, right.start)?;
        self.accepting = right.accepting;
        Ok(self)
    }

    fn copy_nfa(&mut self, other: &Self) -> Result<NfaCopy, LangError> {
        let offset = self.states.len();
        if offset
            .checked_add(other.states.len())
            .is_none_or(|n| n > MAX_NFA_STATES)
        {
            return Err(LangError::TooLarge);
        }
        for state in &other.states {
            let edges = state
                .edges
                .iter()
                .map(|(range, next)| {
                    next.checked_add(offset)
                        .map(|next| (*range, next))
                        .ok_or(LangError::TooLarge)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let epsilon = state
                .epsilon
                .iter()
                .map(|next| next.checked_add(offset).ok_or(LangError::TooLarge))
                .collect::<Result<Vec<_>, _>>()?;
            self.states.push(NfaState { edges, epsilon });
        }
        let accepting = other
            .accepting
            .iter()
            .map(|state| state.checked_add(offset).ok_or(LangError::TooLarge))
            .collect::<Result<BTreeSet<_>, _>>()?;
        Ok(NfaCopy {
            start: other.start.checked_add(offset).ok_or(LangError::TooLarge)?,
            accepting,
        })
    }

    fn copy_dfa(&mut self, automaton: &Automaton) -> Result<NfaCopy, LangError> {
        let offset = self.states.len();
        if offset
            .checked_add(automaton.states.len())
            .is_none_or(|n| n > MAX_NFA_STATES)
        {
            return Err(LangError::TooLarge);
        }
        for state in &automaton.states {
            let edges = state
                .edges
                .iter()
                .map(|(range, next)| {
                    next.checked_add(offset)
                        .map(|next| (*range, next))
                        .ok_or(LangError::TooLarge)
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.states.push(NfaState {
                edges,
                epsilon: Vec::new(),
            });
        }
        let accepting = automaton
            .states
            .iter()
            .enumerate()
            .filter(|(_, state)| state.accepting)
            .map(|(index, _)| index.checked_add(offset).ok_or(LangError::TooLarge))
            .collect::<Result<BTreeSet<_>, _>>()?;
        Ok(NfaCopy {
            start: automaton
                .start
                .checked_add(offset)
                .ok_or(LangError::TooLarge)?,
            accepting,
        })
    }

    fn to_dfa(self) -> Result<Automaton, LangError> {
        let ranges: Vec<CharRange> = self
            .states
            .iter()
            .flat_map(|state| state.edges.iter().map(|(range, _)| *range))
            .collect();
        let alphabet = partition(&ranges);
        let start = closure(&self, BTreeSet::from([self.start]));
        let mut ids = BTreeMap::from([(start.clone(), 0_usize)]);
        let mut queue = VecDeque::from([start]);
        let mut states = Vec::new();
        while let Some(set) = queue.pop_front() {
            let accepting = set.iter().any(|index| self.accepting.contains(index));
            let mut state = State {
                accepting,
                edges: Vec::new(),
            };
            for range in &alphabet {
                let mut targets = BTreeSet::new();
                for index in &set {
                    if let Some(nfa_state) = self.states.get(*index) {
                        targets.extend(nfa_state.edges.iter().filter_map(|(candidate, next)| {
                            candidate.contains(range.lo).then_some(*next)
                        }));
                    }
                }
                let target = closure(&self, targets);
                let next_id = if let Some(existing) = ids.get(&target) {
                    *existing
                } else {
                    let new_id = ids.len();
                    if new_id >= MAX_STATES {
                        return Err(LangError::TooLarge);
                    }
                    ids.insert(target.clone(), new_id);
                    queue.push_back(target);
                    new_id
                };
                state.edges.push((*range, next_id));
            }
            states.push(state);
        }
        Ok(Automaton { states, start: 0 })
    }
}

fn link(nfa: &mut Nfa, sources: &BTreeSet<usize>, target: usize) -> Result<(), LangError> {
    for source in sources {
        let state = nfa.states.get_mut(*source).ok_or(LangError::TooLarge)?;
        state.epsilon.push(target);
    }
    Ok(())
}

fn closure(nfa: &Nfa, mut set: BTreeSet<usize>) -> BTreeSet<usize> {
    let mut queue: VecDeque<usize> = set.iter().copied().collect();
    while let Some(index) = queue.pop_front() {
        if let Some(state) = nfa.states.get(index) {
            for target in &state.epsilon {
                if set.insert(*target) {
                    queue.push_back(*target);
                }
            }
        }
    }
    set
}
