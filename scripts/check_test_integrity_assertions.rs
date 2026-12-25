//! Compares the assertions of a test file before and after a change, token by
//! token, so that formatting does not matter and every removed or changed one is seen.
use super::check_test_integrity_paths::is_test_path;
use super::check_test_ownership::{Token, lexer_tokens, test_scopes};
use std::collections::BTreeMap;
use std::ops::Range;

const CALLS: &[&str] = &["assert_", "ensure", "require"];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Assertion {
    Equal(String, String),
    Differ(String, String),
    Holds(String),
}

impl Assertion {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Equal(left, right) => format!("{left} == {right}"),
            Self::Differ(left, right) => format!("{left} != {right}"),
            Self::Holds(condition) => condition.clone(),
        }
    }

    fn sides(&self) -> Option<(&str, &str)> {
        match self {
            Self::Equal(left, right) | Self::Differ(left, right) => Some((left, right)),
            Self::Holds(_) => None,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) removed: Vec<Assertion>,
    pub(crate) changed: Vec<(Assertion, Assertion)>,
}

/// The parts of a file that are test code: all of a test file, else its test scopes.
pub(crate) fn scopes(path: &str, text: &str) -> Vec<Range<usize>> {
    let tokens = lexer_tokens(text);
    let has_test = attribute_at(&tokens, &["#", "[", "test", "]"]);
    let has_scope = attribute_at(&tokens, &["cfg", "(", "test", ")"]);
    if is_test_path(path) || has_test && !has_scope {
        return std::iter::once(0..text.len()).collect();
    }
    test_scopes(text)
}

fn attribute_at(tokens: &[Token], wanted: &[&str]) -> bool {
    tokens
        .windows(wanted.len())
        .any(|part| starts(part, wanted))
}

fn starts(tokens: &[Token], wanted: &[&str]) -> bool {
    tokens.len() >= wanted.len()
        && tokens
            .iter()
            .zip(wanted)
            .all(|(token, text)| token.text == *text)
}

pub(crate) fn assertions(path: &str, text: &str) -> Vec<Assertion> {
    let scopes = scopes(path, text);
    let tokens = lexer_tokens(text)
        .into_iter()
        .filter(|token| scopes.iter().any(|scope| scope.contains(&token.start)))
        .collect::<Vec<_>>();
    (0..tokens.len())
        .filter_map(|index| assertion_at(&tokens, index))
        .collect()
}

fn assertion_at(tokens: &[Token], index: usize) -> Option<Assertion> {
    let name = tokens.get(index)?.text.as_str();
    let next = tokens.get(index.checked_add(1)?)?.text.as_str();
    let before = index
        .checked_sub(1)
        .and_then(|at| tokens.get(at))
        .map(|token| token.text.as_str());
    let open = if next == "!" && is_assertion_macro(name) {
        index.checked_add(2)?
    } else if next == "(" && !matches!(before, Some("fn" | ".")) && is_assertion_call(name) {
        index.checked_add(1)?
    } else {
        return None;
    };
    let arguments = arguments(tokens, open)?;
    Some(classify(name, next == "!", &arguments))
}

fn is_assertion_macro(name: &str) -> bool {
    name.contains("assert") || name.starts_with("check_") || name.starts_with("ensure")
}

fn is_assertion_call(name: &str) -> bool {
    CALLS.iter().any(|prefix| name.starts_with(prefix))
}

/// The arguments of the call that opens at `open`, one string per argument.
fn arguments(tokens: &[Token], open: usize) -> Option<Vec<Vec<String>>> {
    if !matches!(tokens.get(open)?.text.as_str(), "(" | "[" | "{") {
        return None;
    }
    let mut depth = 0usize;
    let mut out = vec![Vec::new()];
    for token in tokens.get(open..)? {
        match token.text.as_str() {
            "(" | "[" | "{" => depth = depth.saturating_add(1),
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        match (depth, token.text.as_str()) {
            (0, _) => return Some(out.into_iter().filter(|part| !part.is_empty()).collect()),
            (1, ",") => out.push(Vec::new()),
            (1, "(" | "[" | "{") if out.len() == 1 && out.first().is_some_and(Vec::is_empty) => {}
            _ => {
                if let Some(last) = out.last_mut() {
                    last.push(token.text.clone());
                }
            }
        }
    }
    None
}

fn classify(name: &str, is_macro: bool, arguments: &[Vec<String>]) -> Assertion {
    let words = name.split('_').collect::<Vec<_>>();
    let pair = arguments.first().zip(arguments.get(1));
    let has = |word: &str| words.contains(&word);
    match pair {
        Some((left, right)) if has("eq") || has("equal") => {
            Assertion::Equal(join(left), join(right))
        }
        Some((left, right)) if has("ne") => Assertion::Differ(join(left), join(right)),
        _ if is_macro && arguments.len() <= 1
            || is_macro && !has("matches")
            || name == "ensure" =>
        {
            arguments
                .first()
                .map_or_else(|| Assertion::Holds(name.to_owned()), |only| condition(only))
        }
        _ => {
            let all = arguments
                .iter()
                .map(|part| join(part))
                .collect::<Vec<_>>()
                .join(" , ");
            Assertion::Holds(format!("{name} ( {all} )"))
        }
    }
}

/// `ensure!(a == b)` states the same as `assert_eq!(a, b)`.
fn condition(tokens: &[String]) -> Assertion {
    let mut depth = 0usize;
    let mut found = Vec::new();
    for (at, pair) in tokens.windows(2).enumerate() {
        let text = (
            pair.first().map(String::as_str),
            pair.get(1).map(String::as_str),
        );
        match text {
            (Some("(" | "[" | "{"), _) => depth = depth.saturating_add(1),
            (Some(")" | "]" | "}"), _) => depth = depth.saturating_sub(1),
            (Some("&"), Some("&")) | (Some("|"), Some("|")) if depth == 0 => {
                return Assertion::Holds(join(tokens));
            }
            (Some("="), Some("=")) if depth == 0 => found.push((at, true)),
            (Some("!"), Some("=")) if depth == 0 => found.push((at, false)),
            _ => {}
        }
    }
    let split = match found.as_slice() {
        [(at, equal)] => tokens
            .get(..*at)
            .zip(tokens.get(at.saturating_add(2)..))
            .map(|sides| (sides, *equal)),
        _ => None,
    };
    match split {
        Some(((left, right), true)) => Assertion::Equal(join(left), join(right)),
        Some(((left, right), false)) => Assertion::Differ(join(left), join(right)),
        None => Assertion::Holds(join(tokens)),
    }
}

fn join(tokens: &[String]) -> String {
    tokens.join(" ")
}

pub(crate) type Counts = BTreeMap<Assertion, usize>;

pub(crate) fn count(assertions: &[Assertion]) -> Counts {
    let mut counts = Counts::new();
    for assertion in assertions {
        let entry = counts.entry(assertion.clone()).or_default();
        *entry = entry.saturating_add(1);
    }
    counts
}

/// What `left` holds more often than `right`.
pub(crate) fn surplus(left: &Counts, right: &Counts) -> Counts {
    left.iter()
        .filter_map(|(assertion, count)| {
            let kept = right.get(assertion).copied().unwrap_or(0);
            let rest = count.saturating_sub(kept);
            (rest > 0).then(|| (assertion.clone(), rest))
        })
        .collect()
}

/// Splits the assertions a file lost into those that now expect another value and
/// those that are gone. `moved` holds what other changed files gained; what is found there is not lost.
pub(crate) fn compare(old: &Counts, new: &Counts, moved: &mut Counts) -> Change {
    let mut added = surplus(new, old);
    let mut change = Change::default();
    for (assertion, count) in surplus(old, new) {
        for _ in 0..count {
            if let Some(successor) = take_successor(&mut added, &assertion) {
                change.changed.push((assertion.clone(), successor));
            } else if !take(moved, &assertion) {
                change.removed.push(assertion.clone());
            }
        }
    }
    change
}

fn take(counts: &mut Counts, assertion: &Assertion) -> bool {
    match counts.get_mut(assertion) {
        Some(count) if *count > 0 => {
            *count = count.saturating_sub(1);
            true
        }
        _ => false,
    }
}

fn take_successor(added: &mut Counts, lost: &Assertion) -> Option<Assertion> {
    let successor = added
        .iter()
        .find(|(candidate, count)| **count > 0 && same_subject(lost, candidate))
        .map(|(candidate, _)| candidate.clone())?;
    take(added, &successor).then_some(successor)
}

fn same_subject(old: &Assertion, new: &Assertion) -> bool {
    match (old.sides(), new.sides()) {
        (Some((left, right)), Some((new_left, new_right))) => {
            is_subject(left) && left == new_left || is_subject(right) && right == new_right
        }
        _ => false,
    }
}

/// A bare value such as `0`, `true` or `"x"` is an expectation, not what is examined.
fn is_subject(text: &str) -> bool {
    let first = text.chars().next();
    let number = !text.contains(' ') && first.is_some_and(|ch| ch.is_ascii_digit());
    !(number || matches!(text, "true" | "false" | "None") || first == Some('"'))
}

/// Conditions other than `test`, or `not(kani)` which every test build meets, under which a test or a test module is compiled.
pub(crate) fn conditions(path: &str, text: &str) -> BTreeMap<String, usize> {
    let whole_file = is_test_path(path);
    let scopes = scopes(path, text);
    let tokens = lexer_tokens(text);
    let mut found = BTreeMap::new();
    for index in 0..tokens.len() {
        let Some(start) = tokens.get(index).map(|token| token.start) else {
            continue;
        };
        let owned = whole_file || scopes.iter().any(|scope| scope.contains(&start));
        if let Some(condition) = cfg_at(&tokens, index)
            && (owned || covers_test(&tokens, index))
        {
            let count = found.entry(condition).or_insert(0usize);
            *count = count.saturating_add(1);
        }
    }
    found
}

fn cfg_at(tokens: &[Token], index: usize) -> Option<String> {
    let tail = tokens.get(index..)?;
    let open = if starts(tail, &["#", "[", "cfg", "("]) {
        3usize
    } else if starts(tail, &["#", "!", "[", "cfg", "("]) {
        4
    } else {
        return None;
    };
    let parts = arguments(tail, open)?;
    let condition = parts
        .iter()
        .map(|part| join(part))
        .collect::<Vec<_>>()
        .join(" , ");
    (!matches!(condition.as_str(), "test" | "not ( kani )")).then_some(condition)
}

/// Whether the attribute at `index` stands in one group with `#[cfg(test)]` or `#[test]`.
fn covers_test(tokens: &[Token], index: usize) -> bool {
    let mut at = index;
    for _ in 0..16 {
        let Some(tail) = tokens.get(at..) else {
            return false;
        };
        if starts(tail, &["#", "[", "cfg", "(", "test", ")", "]"])
            || starts(tail, &["#", "[", "test", "]"])
        {
            return true;
        }
        let Some(length) = attribute_length(tail) else {
            return false;
        };
        at = at.saturating_add(length);
    }
    false
}

fn attribute_length(tokens: &[Token]) -> Option<usize> {
    if !starts(tokens, &["#", "["]) {
        return None;
    }
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        match token.text.as_str() {
            "[" => depth = depth.saturating_add(1),
            "]" => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return index.checked_add(1);
                }
            }
            _ => {}
        }
    }
    None
}
