use std::ops::Range;

#[path = "check_test_ownership_edges.rs"]
mod check_test_ownership_edges;
#[path = "check_test_ownership_scope.rs"]
mod check_test_ownership_scope;
#[path = "check_test_ownership_lexer.rs"]
mod lexer;
pub(crate) use check_test_ownership_edges::{Target, all_edges, edges};
use check_test_ownership_scope::{
    attribute, closing_brace, constant, is_test_attribute, leading_file_cfg_test, owned_end, starts,
};
pub(crate) use lexer::Token;
use lexer::tokens;

pub(crate) fn lexer_tokens(source: &str) -> Vec<Token> {
    tokens(source)
}

pub(crate) fn test_scopes(source: &str) -> Vec<Range<usize>> {
    let lexed = tokens(source);
    if leading_file_cfg_test(&lexed) {
        return std::iter::once(0..source.len()).collect();
    }
    let mut ranges = Vec::new();
    let mut index = 0usize;
    while index < lexed.len() {
        let tail = lexed.get(index..).unwrap_or_default();
        let owned = match attribute(tail) {
            Some(length) if is_test_attribute(tail) => {
                Some((index, owned_end(&lexed, index.saturating_add(length))))
            }
            _ if starts(
                tail.get(2..).unwrap_or_default(),
                &["{", "#", "!", "[", "cfg", "(", "test", ")", "]"],
            ) && starts(tail, &["mod"]) =>
            {
                closing_brace(&lexed, index.saturating_add(2)).map(|close| (index, close))
            }
            _ => None,
        };
        if let Some((first, last)) = owned
            && let (Some(first), Some(end)) = (lexed.get(first), lexed.get(last))
        {
            ranges.push(first.start..end.end);
            index = last;
        }
        index = index.saturating_add(1);
    }
    ranges
}

pub(crate) fn starts_with(lexed: &[Token], wanted: &[&str]) -> bool {
    starts(lexed, wanted)
}

/// The `cfg(..)` that starts here, if it holds in no build.
pub(crate) fn never_holds(lexed: &[Token]) -> Option<String> {
    let close = check_test_ownership_scope::closing(lexed, 1, "(", ")")?;
    let holds = constant(lexed.get(2..)?, 8);
    let whole = lexed.get(..=close)?.iter();
    (starts(lexed, &["cfg", "("]) && holds == Some(false))
        .then(|| whole.map(|token| token.text.as_str()).collect())
}

/// Whether the `mod` at `offset` stands directly behind `#[cfg(not(test))]`.
pub(crate) fn not_in_tests(source: &str, offset: usize) -> bool {
    let lexed = tokens(source.get(..offset).unwrap_or_default());
    let condition = ["#", "[", "cfg", "(", "not", "(", "test", ")", ")", "]"];
    let start = lexed.len().saturating_sub(condition.len());
    starts(lexed.get(start..).unwrap_or_default(), &condition)
}

/// Where the body that opens at token `open` ends in the source.
pub(crate) fn body_end(lexed: &[Token], open: usize) -> Option<usize> {
    lexed
        .get(closing_brace(lexed, open)?)
        .map(|token| token.end)
}

pub(crate) fn self_test() -> bool {
    let source = r##"
// #[cfg(test)] mod forged { include!("no.rs"); }
let text = r#"#[cfg(test)] include!("fake.rs");"#;
#[cfg(test)] mod tests {
    include!("child.rs");
    #[path = "child_module.rs"] mod child_module;
}
#[kani::proof]
fn proof_case() { assert_eq!(1, 1); }
fn production() { assert_eq!(1, 1); }
"##;
    let ranges = test_scopes(source);
    let owned = ranges
        .iter()
        .filter_map(|range| source.get(range.clone()))
        .collect::<Vec<_>>();
    let found_edges = edges(source, &ranges);
    let test_scope = owned.iter().any(|scope| scope.contains("mod tests"));
    let kani_scope = owned.iter().any(|scope| scope.contains("proof_case"));
    let production = source.find("fn production");
    let production_outside =
        production.is_some_and(|offset| !ranges.iter().any(|range| range.contains(&offset)));
    let macro_hits = panic_hits(source);
    let passed = test_scope
        && kani_scope
        && production_outside
        && macro_hits.len() == 2
        && found_edges.len() == 2
        && found_edges
            .iter()
            .any(|edge| edge.target == Target::Include("child.rs".to_owned()))
        && found_edges
            .iter()
            .any(|edge| matches!(&edge.target, Target::Path(_, path) if path == "child_module.rs"));
    let nested_source = "mod tests { #![cfg(test)] assert_eq!(1, 1); }\nassert_eq!(2, 2);";
    let nested_ranges = test_scopes(nested_source);
    let nested_hits = panic_hits(nested_source);
    let nested_scope_only = nested_hits.len() == 2
        && nested_hits
            .first()
            .is_some_and(|(offset, _)| nested_ranges.iter().any(|range| range.contains(offset)))
        && nested_hits
            .get(1)
            .is_some_and(|(offset, _)| nested_ranges.iter().all(|range| !range.contains(offset)));
    let lifetime_hits = panic_hits("fn lifetime(_: &'static str) { assert!(true); }");
    let char_literal_hits =
        panic_hits("fn character() { let _ = '\\''; let _ = '\\u{7d}'; assert!(true); }");
    let root_cfg = "#![cfg(test)]\nfn root_test() { assert!(true); }";
    let root_cfg_hits = panic_hits(root_cfg);
    let root_cfg_scopes = test_scopes(root_cfg);
    let root_cfg_owned = root_cfg_hits.len() == 1
        && root_cfg_hits
            .first()
            .is_some_and(|(offset, _)| root_cfg_scopes.iter().any(|range| range.contains(offset)));
    let lexical_cases = lifetime_hits.len() == 1 && char_literal_hits.len() == 1;
    if !passed || !nested_scope_only || !lexical_cases || !root_cfg_owned {
        let found_tokens = lexer_tokens(source)
            .into_iter()
            .filter(|token| token.text.contains("include") || token.text.contains("child"))
            .collect::<Vec<_>>();
        eprintln!(
            "ownership lexer details: scopes={owned:?} edges={found_edges:?} tokens={found_tokens:?}"
        );
    }
    passed && nested_scope_only && lexical_cases && root_cfg_owned
}

const PANIC_MACROS: &[&str] = &[
    "assert",
    "assert_eq",
    "assert_ne",
    "panic",
    "todo",
    "unimplemented",
    "unreachable",
];
const PANIC_CALLS: &[&str] = &["abort", "panic_any", "resume_unwind"];

/// The macros and calls that end the thread or the process, also where an import renames one.
pub(crate) fn panic_hits(source: &str) -> Vec<(usize, String)> {
    let lexed = tokens(source);
    let word = |at: Option<usize>| {
        at.and_then(|at| lexed.get(at))
            .map_or("", |token| token.text.as_str())
    };
    let mut hits = Vec::new();
    for (index, token) in lexed.iter().enumerate() {
        let next = word(index.checked_add(1));
        let method = matches!(word(index.checked_sub(1)), "." | "fn");
        let name = token.text.as_str();
        if PANIC_MACROS.contains(&name) && matches!(next, "!" | "as") {
            hits.push((token.start, format!("{name}!")));
        } else if PANIC_CALLS.contains(&name) && matches!(next, "(" | "as") && !method {
            hits.push((token.start, name.to_owned()));
        }
    }
    hits
}
