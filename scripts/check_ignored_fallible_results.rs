//! Finds production code that throws the error of a fallible call away.
mod check_ignored_fallible_results_allow;
mod check_ignored_fallible_results_cases;
mod check_test_ownership;
mod gate_fixture;
mod production_graph;

use check_ignored_fallible_results_allow::{allowed, judge};
use check_test_ownership::Token;
use production_graph::{Graph, Source};
use std::fs;
use std::path::Path;

const ALLOW: &str = "scripts/ignored-fallible-results.allow";
/// A call with such a name writes, sends or decodes something and can fail.
const FALLIBLE: &[&str] = &[
    "append",
    "cancel",
    "commit",
    "create_",
    "fallible",
    "flush",
    "from_bytes",
    "open_",
    "persist",
    "read_to_",
    "remove_dir",
    "remove_file",
    "save_",
    "try_from_parts",
    "try_",
    "write_",
];
const FALLIBLE_WORDS: &[&str] = &["send", "recv", "write", "to_allocvec"];

struct Found {
    class: &'static str,
    offset: usize,
}

fn is_fallible_call(tokens: &[Token], index: usize) -> bool {
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text.as_str());
    let name = text(index);
    let next = index.saturating_add(1);
    let called = text(next) == "(" || text(next) == ":" && text(next.saturating_add(2)) == "<";
    let declared = index
        .checked_sub(1)
        .is_some_and(|before| text(before) == "fn");
    let matches =
        FALLIBLE_WORDS.contains(&name) || FALLIBLE.iter().any(|prefix| name.starts_with(prefix));
    let conversion = name == "try_into" || name.starts_with("try_from") && name != "try_from_parts";
    called && !declared && matches && !conversion
}

/// The end of the statement that `start` belongs to: its `;`, or the bracket that closes around it.
fn statement_end(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        match token.text.as_str() {
            "(" | "[" | "{" => depth = depth.saturating_add(1),
            ")" | "]" | "}" if depth == 0 => return index,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            ";" if depth == 0 => return index,
            _ => {}
        }
    }
    tokens.len()
}

/// The end of the block around `start`.
fn block_end(tokens: &[Token], start: usize) -> usize {
    let mut at = start;
    while tokens.get(at).is_some_and(|token| token.text == ";") || at == start {
        let end = statement_end(tokens, at.saturating_add(1));
        if end <= at {
            break;
        }
        at = end;
    }
    at
}

fn starts(tokens: &[Token], wanted: &[&str]) -> bool {
    check_test_ownership::starts_with(tokens, wanted)
}

fn slice(tokens: &[Token], from: usize, to: usize) -> &[Token] {
    tokens.get(from..to).unwrap_or_default()
}

fn has(tokens: &[Token], text: &str) -> bool {
    tokens.iter().any(|token| token.text == text)
}

fn calls_fallible(tokens: &[Token]) -> bool {
    (0..tokens.len()).any(|index| is_fallible_call(tokens, index))
}

/// `let _ = f();` or `let _outcome = f();` with the name never read again.
fn unread_binding(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    let Some(name) = tail.get(1).map(|token| token.text.as_str()) else {
        return false;
    };
    if !starts(tail, &["let"]) || !name.starts_with('_') {
        return false;
    }
    let end = statement_end(tokens, index);
    let statement = slice(tokens, index, end);
    let later = slice(tokens, end, block_end(tokens, end));
    calls_fallible(statement) && !has(statement, "?") && (name == "_" || !has(later, name))
}

/// Where the expression that ends with these tokens starts.
fn expression_start(tokens: &[Token]) -> usize {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().rev() {
        match token.text.as_str() {
            ")" | "]" => depth = depth.saturating_add(1),
            "(" | "[" if depth > 0 => depth = depth.saturating_sub(1),
            ";" | "{" | "}" | "," | "?" | "(" | "[" if depth == 0 => {
                return index.saturating_add(1);
            }
            _ => {}
        }
    }
    0
}

/// `f().ok()` after a fallible call in the same expression.
fn error_turned_to_none(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    let converts = starts(tail, &[".", "ok", "(", ")"]) || starts(tail, &[".", "err", "(", ")"]);
    let statement = tail.get(4).is_some_and(|token| token.text == ";");
    let head = slice(tokens, 0, index);
    let from = expression_start(head);
    let expression = slice(tokens, from, index);
    converts
        && (calls_fallible(expression)
            || statement && !has(expression, "=") && !has(expression, "return"))
}

/// `Err(_) => {}`, `Err(_error) => ()` and `if let Err(_) = f() {}`.
fn error_arm_does_nothing(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    let unread = tail.get(2).is_some_and(|token| token.text.starts_with('_'));
    let after = slice(tail, 3, tail.len());
    starts(tail, &["Err", "("])
        && unread
        && (starts(after, &[")", "=", ">", "{", "}"]) || starts(after, &[")", "=", ">", "(", ")"]))
}

fn dropped(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    let method = index
        .checked_sub(1)
        .and_then(|at| tokens.get(at))
        .is_some_and(|token| token.text == "." || token.text == "fn");
    let inside = index.saturating_add(2);
    starts(tail, &["drop", "("])
        && !method
        && calls_fallible(slice(tokens, inside, statement_end(tokens, inside)))
}

/// `try_x();` as a statement of its own.
fn bare_call(tokens: &[Token], index: usize) -> bool {
    let name = tokens.get(index).map_or("", |token| token.text.as_str());
    let begins = index
        .checked_sub(1)
        .and_then(|at| tokens.get(at))
        .is_none_or(|token| matches!(token.text.as_str(), ";" | "{" | "}"));
    let end = statement_end(tokens, index);
    let statement = slice(tokens, index, end);
    let ends = tokens.get(end).is_some_and(|token| token.text == ";");
    let simple = !["?", "=", "|", "."].iter().any(|text| has(statement, text));
    begins
        && ends
        && simple
        && (name.starts_with("try_") || name.starts_with("fallible"))
        && is_fallible_call(tokens, index)
}

fn lint_switched_off(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    let end = statement_end(tokens, index.saturating_add(2));
    let before = slice(tokens, index.saturating_sub(4), index);
    let in_tests = starts(before, &["cfg_attr", "(", "test", ","]);
    !in_tests
        && starts(tail, &["allow", "("])
        && ["unused_must_use", "let_underscore_must_use"]
            .iter()
            .any(|lint| has(slice(tokens, index, end), lint))
}

fn findings(source: &Source) -> Vec<Found> {
    let tokens = check_test_ownership::lexer_tokens(&source.text);
    let rules: [(&'static str, fn(&[Token], usize) -> bool); 6] = [
        ("DISCARD-001", bare_call),
        ("DISCARD-002", unread_binding),
        ("DISCARD-003", error_turned_to_none),
        ("DISCARD-004", error_arm_does_nothing),
        ("DISCARD-005", dropped),
        ("DISCARD-006", lint_switched_off),
    ];
    let shipped = tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| !source.is_test(token.start));
    shipped
        .flat_map(|(index, token)| {
            let hit = rules
                .iter()
                .filter(|(_, rule)| rule(&tokens, index))
                .collect::<Vec<_>>();
            hit.into_iter().map(|(class, _)| Found {
                class,
                offset: token.start,
            })
        })
        .collect()
}

/// `path|class|line|text` for every finding.
fn rows(graph: &Graph) -> Vec<[String; 4]> {
    let mut out = Vec::new();
    for (path, source) in &graph.production {
        for found in findings(source) {
            let line = source.line(found.offset);
            let text = source
                .text
                .lines()
                .nth(line.saturating_sub(1))
                .unwrap_or_default()
                .trim();
            out.push([
                path.clone(),
                found.class.to_owned(),
                line.to_string(),
                text.to_owned(),
            ]);
        }
    }
    out
}

fn main() -> Result<(), String> {
    if !check_ignored_fallible_results_cases::run() {
        return Err("self-test failed".to_owned());
    }
    println!("FixturePass: ignored fallible results");
    let list = fs::read_to_string(ALLOW).map_err(|error| format!("{ALLOW}: {error}"))?;
    let graph = production_graph::load(Path::new("."))?;
    let (justified, violations) = judge(&rows(&graph), &allowed(&list)?);
    justified
        .iter()
        .chain(&violations)
        .for_each(|row| println!("{row}"));
    println!(
        "ScanSummary|production={}|violations={}|justified={}",
        graph.production.len(),
        violations.len(),
        justified.len()
    );
    if violations.is_empty() {
        println!("NoViolationFound");
        return Ok(());
    }
    std::process::exit(2);
}
