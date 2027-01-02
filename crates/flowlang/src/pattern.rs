//! Regular languages of Unicode scalar text, parsed without a regex crate.

mod automaton;
mod decisions;
mod parser;
mod range;

use std::collections::BTreeMap;

use crate::ast::RelOp;

pub use decisions::LengthSet;

use automaton::Automaton;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LangError {
    /// Malformed syntax, an over-limit pattern, or its initial subset construction.
    Syntax,
    /// A derived construction exceeds its limit.
    TooLarge,
}

#[derive(Clone, Debug)]
enum Goal {
    Any,
    None,
    Literal(String),
    Pattern(String),
    Length(u64, Option<u64>),
    Order(RelOp, String),
    And(Vec<Goal>),
    Or(Vec<Goal>),
    Not(Box<Goal>),
    Cat(Vec<Goal>),
}

impl Goal {
    fn render(&self) -> String {
        match self {
            Self::Any => "(any)".to_owned(),
            Self::None => "(none)".to_owned(),
            Self::Literal(text) => format!("(lit {})", quote(text)),
            Self::Pattern(pattern) => format!("(pat {})", quote(pattern)),
            Self::Length(lo, hi) => match hi {
                Some(hi) => format!("(len {lo} {hi})"),
                None => format!("(len {lo} inf)"),
            },
            Self::Order(operator, text) => {
                format!("(order {} {})", operator_name(*operator), quote(text))
            }
            Self::And(nodes) => render_many("and", nodes),
            Self::Or(nodes) => render_many("or", nodes),
            Self::Not(node) => format!("(not {})", node.render()),
            Self::Cat(nodes) => render_many("cat", nodes),
        }
    }
}

fn render_many(name: &str, nodes: &[Goal]) -> String {
    let mut result = format!("({name}");
    for node in nodes {
        result.push(' ');
        result.push_str(&node.render());
    }
    result.push(')');
    result
}

#[derive(Clone, Debug)]
enum Repr {
    Dfa(Automaton),
    /// Length bounds are kept symbolic so even enormous intervals need no
    /// allocation. Operations requiring a DFA materialize them fallibly.
    Length {
        lo: u64,
        hi: Option<u64>,
    },
}

/// A regular language over complete Unicode strings.
#[derive(Clone, Debug)]
pub struct Lang {
    repr: Repr,
    goal: Goal,
}

impl Lang {
    pub fn parse(pattern: &str) -> Result<Self, LangError> {
        let ast = parser::parse(pattern)?;
        let automaton = Automaton::from_ast(&ast).map_err(|_| LangError::Syntax)?;
        Ok(Self {
            repr: Repr::Dfa(automaton),
            goal: Goal::Pattern(pattern.to_owned()),
        })
    }

    pub fn literal(text: &str) -> Self {
        Self::dfa(Automaton::literal(text), Goal::Literal(text.to_owned()))
    }

    pub fn any() -> Self {
        Self::dfa(Automaton::any(), Goal::Any)
    }

    pub fn none() -> Self {
        Self::dfa(Automaton::empty(), Goal::None)
    }

    pub fn byte_len(lo: u64, hi: Option<u64>) -> Self {
        if hi.is_some_and(|hi| hi < lo) {
            return Self::none();
        }
        Self {
            repr: Repr::Length { lo, hi },
            goal: Goal::Length(lo, hi),
        }
    }

    pub fn order(operator: RelOp, text: &str) -> Self {
        Self::dfa(
            Automaton::order(operator, text),
            Goal::Order(operator, text.to_owned()),
        )
    }

    pub fn and(&self, other: &Self) -> Result<Self, LangError> {
        Ok(Self::dfa(
            self.materialize()?.intersect(&other.materialize()?)?,
            Goal::And(vec![self.goal.clone(), other.goal.clone()]),
        ))
    }

    pub fn or(&self, other: &Self) -> Result<Self, LangError> {
        Ok(Self::dfa(
            self.materialize()?.unite(&other.materialize()?)?,
            Goal::Or(vec![self.goal.clone(), other.goal.clone()]),
        ))
    }

    pub fn not(&self) -> Result<Self, LangError> {
        Ok(Self::dfa(
            self.materialize()?.complement()?,
            Goal::Not(Box::new(self.goal.clone())),
        ))
    }

    pub fn concat(&self, other: &Self) -> Result<Self, LangError> {
        Ok(Self::dfa(
            self.materialize()?.concatenate(&other.materialize()?)?,
            Goal::Cat(vec![self.goal.clone(), other.goal.clone()]),
        ))
    }

    pub fn is_empty(&self) -> bool {
        match &self.repr {
            Repr::Dfa(automaton) => automaton.is_empty(),
            Repr::Length { .. } => false,
        }
    }

    pub fn contains(&self, text: &str) -> bool {
        match &self.repr {
            Repr::Dfa(automaton) => automaton.contains(text),
            Repr::Length { lo, hi } => {
                length_fits(u64::try_from(text.len()).unwrap_or(u64::MAX), *lo, *hi)
            }
        }
    }

    pub fn is_subset(&self, other: &Self) -> Result<bool, LangError> {
        match (&self.repr, &other.repr) {
            (Repr::Length { lo: a, hi: ah }, Repr::Length { lo: b, hi: bh }) => {
                Ok(*a >= *b && upper_within(*ah, *bh))
            }
            _ => self.materialize()?.is_subset(&other.materialize()?),
        }
    }

    /// Least and greatest accepted byte length. An empty language returns
    /// `(0, Some(0))`; `None` as the upper bound means unbounded above.
    pub fn byte_lengths(&self) -> (u64, Option<u64>) {
        match &self.repr {
            Repr::Length { lo, hi } => (*lo, *hi),
            Repr::Dfa(automaton) => decisions::lengths(automaton).bounds(),
        }
    }

    /// Number of distinct texts when finite and within `limit`; otherwise None.
    pub fn count_up_to(&self, limit: u64) -> Option<u64> {
        match &self.repr {
            Repr::Length { lo, hi } => count_lengths(*lo, *hi, limit),
            Repr::Dfa(automaton) => decisions::lengths(automaton).count_up_to(limit),
        }
    }

    pub fn lengths(&self) -> LengthSet {
        match &self.repr {
            Repr::Length { lo, hi } => LengthSet::interval(*lo, *hi),
            Repr::Dfa(automaton) => decisions::lengths(automaton),
        }
    }

    pub fn to_goal(&self) -> String {
        self.goal.render()
    }

    fn dfa(automaton: Automaton, goal: Goal) -> Self {
        Self {
            repr: Repr::Dfa(automaton),
            goal,
        }
    }

    fn materialize(&self) -> Result<Automaton, LangError> {
        match &self.repr {
            Repr::Dfa(automaton) => Ok(automaton.clone()),
            Repr::Length { lo, hi } => Automaton::byte_len(*lo, *hi),
        }
    }
}

fn length_fits(length: u64, lo: u64, hi: Option<u64>) -> bool {
    length >= lo && hi.is_none_or(|hi| length <= hi)
}

fn upper_within(left: Option<u64>, right: Option<u64>) -> bool {
    match (left, right) {
        (_, None) => true,
        (None, Some(_)) => false,
        (Some(left), Some(right)) => left <= right,
    }
}

fn count_lengths(lo: u64, hi: Option<u64>, limit: u64) -> Option<u64> {
    let hi = hi?;
    let mut total = 0_u128;
    let cap = u128::from(limit).checked_add(1)?;
    for length in lo..=hi {
        total = total.checked_add(length_count(length)?)?;
        if total > u128::from(limit) {
            return None;
        }
        if total >= cap && length < hi {
            return None;
        }
    }
    u64::try_from(total).ok()
}

fn length_count(length: u64) -> Option<u128> {
    if length == 0 {
        return Some(1);
    }
    // Count scalar sequences by final UTF-8 width. Each prior length contributes
    // the multiplicity of scalars having that width.
    let mut counts = BTreeMap::from([(0_u64, 1_u128)]);
    let mut current = 0_u64;
    while current < length {
        let mut next = BTreeMap::new();
        for (used, count) in counts {
            for width in 1_u64..=4 {
                let total = used.checked_add(width)?;
                if total > length {
                    continue;
                }
                let multiplicity = match width {
                    1 => 128,
                    2 => 1_920,
                    3 => 63_488,
                    _ => 1_048_576,
                };
                let entry = next.entry(total).or_insert(0_u128);
                *entry = entry.checked_add(count.checked_mul(multiplicity)?)?;
            }
        }
        current = current.checked_add(1)?;
        counts = next;
    }
    counts.get(&length).copied()
}

fn operator_name(operator: RelOp) -> &'static str {
    match operator {
        RelOp::Eq => "==",
        RelOp::Ne => "!=",
        RelOp::Le => "<=",
        RelOp::Ge => ">=",
        RelOp::Lt => "<",
        RelOp::Gt => ">",
    }
}

fn quote(text: &str) -> String {
    let mut result = String::from("\"");
    for byte in text.bytes() {
        if (0x20..=0x7e).contains(&byte) && byte != b'"' && byte != b'\\' {
            result.push(char::from(byte));
        } else {
            result.push_str(&format!("\\x{byte:02X}"));
        }
    }
    result.push('"');
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_text_and_empty_alternatives() -> Result<(), String> {
        let lang = Lang::parse("a|").map_err(|error| format!("{error:?}"))?;
        if !lang.contains("") || !lang.contains("a") || lang.contains("aa") {
            return Err("whole-text or empty alternative mismatch".into());
        }
        if !lang
            .is_subset(&Lang::any())
            .map_err(|error| format!("{error:?}"))?
        {
            return Err("language is not a subset of any text".into());
        }
        Ok(())
    }

    #[test]
    fn unicode_complement_and_utf8_lengths() -> Result<(), String> {
        let digits = Lang::parse("[0-9]+").map_err(|error| format!("{error:?}"))?;
        if !digits.contains("012") || digits.contains("x") || digits.contains("") {
            return Err("digit language mismatch".into());
        }
        if digits.byte_lengths() != (1, None) {
            return Err("unbounded byte lengths mismatch".into());
        }
        let literal = Lang::literal("é");
        if !literal.contains("é") || literal.contains("") {
            return Err(format!(
                "literal automaton acceptance mismatch: {:?}",
                literal.repr
            ));
        }
        if literal.byte_lengths() != (2, Some(2)) || literal.count_up_to(10) != Some(1) {
            return Err(format!(
                "UTF-8 length or finite count mismatch: {:?}, {:?}",
                literal.byte_lengths(),
                literal.count_up_to(10)
            ));
        }
        Ok(())
    }

    #[test]
    fn refusals_and_rendering() -> Result<(), String> {
        if Lang::parse("[z-a]").is_ok()
            || Lang::parse("a{1001}").is_ok()
            || Lang::parse("a{4097}").is_ok()
        {
            return Err("invalid pattern was accepted".into());
        }
        if Lang::parse("a|")
            .map_err(|error| format!("{error:?}"))?
            .to_goal()
            != "(pat \"a|\")"
        {
            return Err("pattern goal was not preserved".into());
        }
        if Lang::literal("a\"\n").to_goal() != "(lit \"a\\x22\\x0A\")" {
            return Err("literal goal escaping mismatch".into());
        }
        Ok(())
    }
}
