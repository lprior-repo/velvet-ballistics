//! Whole-text regular patterns used by typed data and the text built-ins.
//! Checker-only automaton operations belong to the shared `pattern` lane.

use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPattern {
    node: Node,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Empty,
    Literal(char),
    Dot,
    Class {
        items: Vec<ClassItem>,
        negated: bool,
    },
    Cat(Vec<TextPattern>),
    Alt(Vec<TextPattern>),
    Repeat {
        node: Box<TextPattern>,
        min: u32,
        max: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ClassItem {
    Range(char, char),
    Digit,
    Word,
    Space,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternError;

impl TextPattern {
    #[must_use]
    pub fn contains(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        self.ends(&chars, 0).contains(&chars.len())
    }

    /// All end positions, as Unicode scalar indices.
    #[must_use]
    pub fn ends(&self, chars: &[char], start: usize) -> BTreeSet<usize> {
        if start > chars.len() {
            return BTreeSet::new();
        }
        self.walk(chars, start, 0)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.contains("")
    }

    /// Least and greatest UTF-8 byte lengths, when the language is bounded.
    #[must_use]
    pub fn byte_lengths(&self) -> (u64, Option<u64>) {
        lengths(&self.node)
    }

    fn walk(&self, chars: &[char], at: usize, depth: usize) -> BTreeSet<usize> {
        if depth > 4096 || at > chars.len() {
            return BTreeSet::new();
        }
        match &self.node {
            Node::Empty => BTreeSet::from([at]),
            Node::Literal(wanted) => chars
                .get(at)
                .filter(|ch| *ch == wanted)
                .map_or_else(BTreeSet::new, |_| BTreeSet::from([at.saturating_add(1)])),
            Node::Dot => chars
                .get(at)
                .map_or_else(BTreeSet::new, |_| BTreeSet::from([at.saturating_add(1)])),
            Node::Class { items, negated } => {
                chars.get(at).copied().map_or_else(BTreeSet::new, |ch| {
                    let inside = items.iter().any(|item| match item {
                        ClassItem::Range(lo, hi) => (*lo..=*hi).contains(&ch),
                        ClassItem::Digit => ch.is_ascii_digit(),
                        ClassItem::Word => ch.is_ascii_alphanumeric() || ch == '_',
                        ClassItem::Space => matches!(ch, ' ' | '\t' | '\n' | '\r'),
                    });
                    if inside != *negated {
                        BTreeSet::from([at.saturating_add(1)])
                    } else {
                        BTreeSet::new()
                    }
                })
            }
            Node::Alt(parts) => {
                let mut out = BTreeSet::new();
                for part in parts {
                    out.extend(part.walk(chars, at, depth.saturating_add(1)));
                }
                out
            }
            Node::Cat(parts) => {
                let mut positions = BTreeSet::from([at]);
                for part in parts {
                    let mut next = BTreeSet::new();
                    for position in positions {
                        next.extend(part.walk(chars, position, depth.saturating_add(1)));
                    }
                    positions = next;
                    if positions.is_empty() {
                        break;
                    }
                }
                positions
            }
            Node::Repeat { node, min, max } => {
                let minimum = usize::try_from(*min).unwrap_or(usize::MAX);
                let limit = max.map_or_else(
                    || minimum.saturating_add(chars.len().saturating_sub(at)),
                    |n| usize::try_from(n).unwrap_or(usize::MAX),
                );
                let mut positions = BTreeSet::from([at]);
                let mut out = BTreeSet::new();
                for count in 0..=limit {
                    if count >= minimum {
                        out.extend(positions.iter().copied());
                    }
                    if count == limit {
                        break;
                    }
                    let mut next = BTreeSet::new();
                    for position in &positions {
                        next.extend(node.walk(chars, *position, depth.saturating_add(1)));
                    }
                    if next == positions {
                        // Further repetitions make no new positions. If the
                        // minimum is still ahead, identical empty iterations
                        // can satisfy it without changing the accepted text.
                        if count < minimum {
                            out.extend(positions.iter().copied());
                        }
                        break;
                    }
                    positions = next;
                    if positions.is_empty() {
                        break;
                    }
                }
                out
            }
        }
    }
}

fn lengths(node: &Node) -> (u64, Option<u64>) {
    match node {
        Node::Empty => (0, Some(0)),
        Node::Literal(ch) => {
            let n = u64::try_from(ch.len_utf8()).unwrap_or(u64::MAX);
            (n, Some(n))
        }
        Node::Dot => (1, Some(4)),
        Node::Class { items, negated } => {
            if *negated {
                return (1, Some(4));
            }
            let mut low = 4;
            let mut high = 1;
            for item in items {
                let (lo, hi) = match item {
                    ClassItem::Range(a, b) => (a.len_utf8(), b.len_utf8()),
                    ClassItem::Digit | ClassItem::Word | ClassItem::Space => (1, 1),
                };
                low = low.min(u64::try_from(lo).unwrap_or(u64::MAX));
                high = high.max(u64::try_from(hi).unwrap_or(0));
            }
            if items.is_empty() {
                (0, Some(0))
            } else {
                (low, Some(high))
            }
        }
        Node::Alt(parts) => {
            let mut low = u64::MAX;
            let mut high = Some(0_u64);
            for part in parts {
                let (lo, hi) = lengths(&part.node);
                low = low.min(lo);
                high = match (high, hi) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
            }
            if parts.is_empty() {
                (0, Some(0))
            } else {
                (low, high)
            }
        }
        Node::Cat(parts) => {
            let mut low = 0_u64;
            let mut high = Some(0_u64);
            for part in parts {
                let (lo, hi) = lengths(&part.node);
                low = low.saturating_add(lo);
                high = match (high, hi) {
                    (Some(a), Some(b)) => a.checked_add(b),
                    _ => None,
                };
            }
            (low, high)
        }
        Node::Repeat { node, min, max } => {
            let (lo, hi) = lengths(&node.node);
            let low = lo.saturating_mul(u64::from(*min));
            let high = max.and_then(|n| hi.and_then(|h| h.checked_mul(u64::from(n))));
            (low, high)
        }
    }
}

pub fn parse(text: &str) -> Result<TextPattern, PatternError> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        at: 0,
        positions: 0,
    };
    let pattern = parser.alternatives()?;
    if parser.at == parser.chars.len() && parser.positions <= 4096 {
        Ok(pattern)
    } else {
        Err(PatternError)
    }
}

struct Parser {
    chars: Vec<char>,
    at: usize,
    positions: usize,
}

impl Parser {
    fn alternatives(&mut self) -> Result<TextPattern, PatternError> {
        let mut parts = vec![self.sequence()?];
        while self.peek() == Some('|') {
            self.bump();
            parts.push(self.sequence()?);
        }
        Ok(if parts.len() == 1 {
            parts.pop().ok_or(PatternError)?
        } else {
            TextPattern {
                node: Node::Alt(parts),
            }
        })
    }

    fn sequence(&mut self) -> Result<TextPattern, PatternError> {
        let mut parts = Vec::new();
        while !matches!(self.peek(), None | Some('|' | ')')) {
            let mut part = self.unit()?;
            if let Some((min, max)) = self.repetition()? {
                if max.is_some_and(|n| n < min) {
                    return Err(PatternError);
                }
                self.positions = self
                    .positions
                    .checked_add(
                        usize::try_from(max.unwrap_or(min))
                            .unwrap_or(usize::MAX)
                            .saturating_mul(1),
                    )
                    .ok_or(PatternError)?;
                if self.positions > 4096 {
                    return Err(PatternError);
                }
                part = TextPattern {
                    node: Node::Repeat {
                        node: Box::new(part),
                        min,
                        max,
                    },
                };
            }
            parts.push(part);
        }
        Ok(match parts.len() {
            0 => TextPattern { node: Node::Empty },
            1 => parts.pop().ok_or(PatternError)?,
            _ => TextPattern {
                node: Node::Cat(parts),
            },
        })
    }

    fn unit(&mut self) -> Result<TextPattern, PatternError> {
        self.positions = self.positions.checked_add(1).ok_or(PatternError)?;
        match self.bump().ok_or(PatternError)? {
            '.' => Ok(TextPattern { node: Node::Dot }),
            '(' => {
                let inside = self.alternatives()?;
                if self.bump() != Some(')') {
                    return Err(PatternError);
                }
                Ok(inside)
            }
            '[' => self.class(),
            '\\' => self.escape(false),
            '*' | '+' | '?' | '{' | '}' | ']' | '^' => Err(PatternError),
            ch => Ok(TextPattern {
                node: Node::Literal(ch),
            }),
        }
    }

    fn escape(&mut self, in_class: bool) -> Result<TextPattern, PatternError> {
        let ch = self.bump().ok_or(PatternError)?;
        let node = match ch {
            'd' => Node::Class {
                items: vec![ClassItem::Digit],
                negated: false,
            },
            'w' => Node::Class {
                items: vec![ClassItem::Word],
                negated: false,
            },
            's' => Node::Class {
                items: vec![ClassItem::Space],
                negated: false,
            },
            '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '-' => {
                Node::Literal(ch)
            }
            _ if in_class => return Err(PatternError),
            _ => return Err(PatternError),
        };
        Ok(TextPattern { node })
    }

    fn class(&mut self) -> Result<TextPattern, PatternError> {
        let negated = if self.peek() == Some('^') {
            self.bump();
            true
        } else {
            false
        };
        let mut items = Vec::new();
        loop {
            match self.bump().ok_or(PatternError)? {
                ']' => break,
                '\\' => {
                    let escaped = self.escape(true)?;
                    let Node::Class {
                        items: mut extra,
                        negated: false,
                    } = escaped.node
                    else {
                        return Err(PatternError);
                    };
                    items.append(&mut extra);
                }
                lo => {
                    if self.peek() == Some('-')
                        && self
                            .chars
                            .get(self.at.saturating_add(1))
                            .is_some_and(|ch| *ch != ']')
                    {
                        self.bump();
                        let hi = self.bump().ok_or(PatternError)?;
                        if hi == '\\' || lo > hi {
                            return Err(PatternError);
                        }
                        items.push(ClassItem::Range(lo, hi));
                    } else {
                        items.push(ClassItem::Range(lo, lo));
                    }
                }
            }
        }
        if items.is_empty() {
            return Err(PatternError);
        }
        Ok(TextPattern {
            node: Node::Class { items, negated },
        })
    }

    fn repetition(&mut self) -> Result<Option<(u32, Option<u32>)>, PatternError> {
        match self.peek() {
            Some('*') => {
                self.bump();
                Ok(Some((0, None)))
            }
            Some('+') => {
                self.bump();
                Ok(Some((1, None)))
            }
            Some('?') => {
                self.bump();
                Ok(Some((0, Some(1))))
            }
            Some('{') => {
                self.bump();
                let min = self.number()?;
                let max = if self.peek() == Some(',') {
                    self.bump();
                    if self.peek() == Some('}') {
                        None
                    } else {
                        Some(self.number()?)
                    }
                } else {
                    Some(min)
                };
                if self.bump() != Some('}') {
                    return Err(PatternError);
                }
                Ok(Some((min, max)))
            }
            _ => Ok(None),
        }
    }

    fn number(&mut self) -> Result<u32, PatternError> {
        let mut value = 0_u32;
        let mut any = false;
        while let Some(ch) = self.peek() {
            let digit = ch.to_digit(10).ok_or(PatternError)?;
            value = value
                .checked_mul(10)
                .and_then(|n| n.checked_add(digit))
                .ok_or(PatternError)?;
            if value > 1000 {
                return Err(PatternError);
            }
            any = true;
            self.bump();
        }
        if any { Ok(value) } else { Err(PatternError) }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.at = self.at.saturating_add(1);
        Some(ch)
    }
}
