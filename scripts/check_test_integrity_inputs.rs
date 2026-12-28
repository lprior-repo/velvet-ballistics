//! What a test runs on and whether it runs to its end, function by function.
use super::check_test_integrity_assertions::{scopes, starts};
use super::check_test_integrity_functions::{Function, closing, functions, owner, text};
use super::check_test_ownership::{Token, lexer_tokens};
use std::collections::BTreeMap;

type Counts = BTreeMap<String, usize>;

#[derive(Default)]
struct Facts {
    is_test: bool,
    /// Places where the function ends early as if it had passed, or a branch that always or never holds.
    skips: Counts,
    /// Generators, ranges and case counts.
    inputs: Counts,
    /// Conditions under which an input is thrown away.
    assumptions: Counts,
}

/// The successes that a test can report before its end.
const SUCCESS: &[&[&str]] = &[
    &["return", "Ok", "(", "(", ")", ")"],
    &["return", "}"],
    &["return", ","],
];
const CONSTANT: &[&[&str]] = &[
    &["if", "true", "{"],
    &["if", "false", "{"],
    &["while", "false", "{"],
    &["|", "false", ")"],
    &["|", "true", ")"],
];

/// The two findings for a changed file: what is skipped now, and which inputs became others.
pub(crate) fn compare(
    (old_path, old): (&str, &str),
    (path, new): (&str, &str),
) -> (Vec<String>, Vec<String>) {
    let before = facts(old_path, old);
    let (mut skipped, mut narrowed) = (Vec::new(), Vec::new());
    for (name, now) in facts(path, new) {
        let then = before.get(&name);
        let none = Counts::new();
        if now.is_test || then.is_some() {
            let known = then.map_or(&none, |then| &then.skips);
            let more = surplus(&now.skips, known);
            skipped.extend(more.map(|skip| format!("+ {name}: {skip}")));
        }
        let known = then.map_or(&none, |then| &then.assumptions);
        let more = surplus(&now.assumptions, known);
        let more = more.filter(|condition| then.is_some() || condition == "false");
        narrowed.extend(more.map(|condition| format!("+ {name}: only if {condition}")));
        let Some(then) = then else { continue };
        let lost = surplus(&then.inputs, &now.inputs).collect::<Vec<_>>();
        if !lost.is_empty() {
            narrowed.extend(lost.into_iter().map(|input| format!("- {name}: {input}")));
            let gained = surplus(&now.inputs, &then.inputs);
            narrowed.extend(gained.map(|input| format!("+ {name}: {input}")));
        }
    }
    (skipped, narrowed)
}

fn surplus(left: &Counts, right: &Counts) -> impl Iterator<Item = String> {
    left.iter()
        .filter(|(key, count)| right.get(*key).copied().unwrap_or(0) < **count)
        .map(|(key, _)| key.clone())
}

/// The facts by function name. What stands outside every function has the empty name.
fn facts(path: &str, source: &str) -> BTreeMap<String, Facts> {
    let tokens = lexer_tokens(source);
    let scopes = scopes(path, source);
    let functions = functions(&tokens);
    let mut out = BTreeMap::<String, Facts>::new();
    let in_test = |at: usize| {
        let start = tokens.get(at).map_or(usize::MAX, |token| token.start);
        scopes.iter().any(|scope| scope.contains(&start))
    };
    for function in functions.iter().filter(|one| in_test(one.body.start)) {
        let entry = out.entry(function.name.clone()).or_default();
        entry.is_test |= function.is_test;
        for input in generators(&tokens, function) {
            add(&mut entry.inputs, input);
        }
    }
    for at in (0..tokens.len()).filter(|at| in_test(*at)) {
        let tail = tokens.get(at..).unwrap_or_default();
        let function = owner(&functions, at);
        let name = function.map_or_else(String::new, |function| function.name.clone());
        let facts = out.entry(name).or_default();
        if let Some(function) = function
            && let Some(skip) = skip(tail)
            && !is_last(&tokens, at, function)
        {
            add(&mut facts.skips, skip);
        }
        if starts(tail, &["prop_assume", "!", "("]) {
            let close = closing(tail, 2).unwrap_or(tail.len());
            add(&mut facts.assumptions, words(tail, 3, close));
        }
        if let Some(input) = case_count(tail).or_else(|| range(&tokens, at))
            && !functions.iter().any(|one| one.signature.contains(&at))
        {
            add(&mut facts.inputs, input);
        }
    }
    out
}

fn add(counts: &mut Counts, key: String) {
    let count = counts.entry(key).or_default();
    *count = count.saturating_add(1);
}

fn words(tokens: &[Token], from: usize, to: usize) -> String {
    let words = tokens.get(from..to).unwrap_or_default().iter();
    words
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn skip(tail: &[Token]) -> Option<String> {
    if SUCCESS.iter().any(|success| starts(tail, success)) {
        return Some("returns early".to_owned());
    }
    let constant = CONSTANT.iter().find(|constant| starts(tail, constant))?;
    Some(constant.join(" "))
}

/// `return Ok(());` as the last statement skips nothing.
fn is_last(tokens: &[Token], at: usize, function: &Function) -> bool {
    let rest = tokens.get(at..function.body.end).unwrap_or_default();
    let ends = SUCCESS
        .iter()
        .any(|success| rest.len() <= success.len().saturating_add(1));
    ends && starts(rest, &["return"]) && rest.iter().all(|token| token.text != "}")
}

/// `x in 1..=12` in the head of a property test, and the body of a function that makes a strategy.
fn generators(tokens: &[Token], function: &Function) -> Vec<String> {
    let signature = tokens.get(function.signature.clone()).unwrap_or_default();
    let mut out = Vec::new();
    if signature
        .iter()
        .any(|token| matches!(token.text.as_str(), "Strategy" | "BoxedStrategy"))
    {
        out.push(words(tokens, function.body.start, function.body.end));
    }
    let end = closing(signature, 0).unwrap_or(0);
    let mut from = 1usize;
    while from < end {
        let mut depth = 0usize;
        let to = (from..end).find(|at| {
            match text(signature, *at) {
                "(" | "[" | "{" => depth = depth.saturating_add(1),
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && text(signature, *at) == ","
        });
        let to = to.unwrap_or(end);
        let argument = signature.get(from..to).unwrap_or_default();
        if argument.iter().any(|token| token.text == "in") {
            out.push(words(signature, from, to));
        }
        from = to.saturating_add(1);
    }
    out
}

/// `with_cases(256)` and `cases: 256`.
fn case_count(tail: &[Token]) -> Option<String> {
    let counted = starts(tail, &["with_cases", "("]) || starts(tail, &["cases", ":"]);
    counted.then(|| words(tail, 0, 3))
}

/// The other end of the number or path, such as `u8::MAX`, that starts at `from`.
fn operand(
    tokens: &[Token],
    from: usize,
    step: fn(usize, usize) -> Option<usize>,
) -> Option<usize> {
    let word =
        |at: usize| text(tokens, at).starts_with(|ch: char| ch.is_alphanumeric() || ch == '_');
    let mut at = Some(from).filter(|at| word(*at))?;
    while let Some(next) = step(at, 3)
        && word(next)
        && (1..3).all(|by| step(at, by).is_some_and(|colon| text(tokens, colon) == ":"))
    {
        at = next;
    }
    Some(at)
}

/// A range between numbers or constants, unless it cuts a slice.
fn range(tokens: &[Token], at: usize) -> Option<String> {
    let dots = text(tokens, at) == "." && text(tokens, at.checked_add(1)?) == ".";
    let before = at.checked_sub(1)?;
    if !dots || text(tokens, before) == "." {
        return None;
    }
    let left = operand(tokens, before, usize::checked_sub)?;
    let first = at.saturating_add(if text(tokens, at.saturating_add(2)) == "=" {
        3
    } else {
        2
    });
    let right = operand(tokens, first, usize::checked_add)?;
    let outside = left.checked_sub(1).map_or("", |at| text(tokens, at));
    let number = |at: usize| text(tokens, at).starts_with(|ch: char| ch.is_ascii_digit());
    let sign = usize::from(outside == "-");
    (outside != "[" && (number(left) || number(right)))
        .then(|| words(tokens, left.saturating_sub(sign), right.saturating_add(1)))
}
