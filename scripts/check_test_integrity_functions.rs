//! The functions of a source file, and what each of them says.
use super::check_test_integrity_assertions::starts;
use super::check_test_ownership::Token;
use std::ops::Range;

pub(crate) struct Function {
    pub(crate) name: String,
    /// It has a test attribute, or it is the `main` of a harness.
    pub(crate) is_test: bool,
    /// The tokens between the name and the body.
    pub(crate) signature: Range<usize>,
    /// The tokens between the braces.
    pub(crate) body: Range<usize>,
}

const QUALIFIERS: &[&str] = &[
    "pub", "async", "const", "unsafe", "extern", "\"C\"", "(", ")", "crate", "super",
];

pub(crate) fn functions(tokens: &[Token]) -> Vec<Function> {
    let named = (0..tokens.len()).filter(|at| text(tokens, *at) == "fn");
    named.filter_map(|at| function(tokens, at)).collect()
}

fn function(tokens: &[Token], at: usize) -> Option<Function> {
    let name = tokens.get(at.checked_add(1)?)?.text.clone();
    let start = at.checked_add(2)?;
    if !name.starts_with(|ch: char| ch.is_alphabetic() || ch == '_') {
        return None;
    }
    let mut depth = 0usize;
    let open = (start..tokens.len()).find(|index| {
        match text(tokens, *index) {
            "(" | "[" => depth = depth.saturating_add(1),
            ")" | "]" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && matches!(text(tokens, *index), "{" | ";")
    })?;
    let close = closing(tokens, open)?;
    Some(Function {
        is_test: name == "main" || has_test_attribute(tokens, at),
        name,
        signature: start..open,
        body: open.checked_add(1)?..close,
    })
}

pub(crate) fn text(tokens: &[Token], at: usize) -> &str {
    tokens.get(at).map_or("", |token| token.text.as_str())
}

/// The bracket that closes the one at `open`.
pub(crate) fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match token.text.as_str() {
            "(" | "[" | "{" => depth = depth.saturating_add(1),
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 {
            return (index > open).then_some(index);
        }
    }
    None
}

/// `#[test]`, `#[tokio::test(..)]`, `#[test_case(..)]` or `#[kani::proof]` in front of the `fn`.
fn has_test_attribute(tokens: &[Token], at: usize) -> bool {
    let mut end = at;
    loop {
        while end > 0 && QUALIFIERS.contains(&text(tokens, end.saturating_sub(1))) {
            end = end.saturating_sub(1);
        }
        let Some(start) = attribute_start(tokens, end) else {
            return false;
        };
        let path = tokens.get(start.saturating_add(2)..end).unwrap_or_default();
        let last = path
            .iter()
            .map(|token| token.text.as_str())
            .take_while(|text| !matches!(*text, "(" | "]" | "="))
            .last();
        if starts(path, &["kani", ":", ":", "proof"])
            || last.is_some_and(|last| last == "test" || last.starts_with("test_"))
        {
            return true;
        }
        end = start;
    }
}

/// Where the attribute that ends in front of `end` starts.
fn attribute_start(tokens: &[Token], end: usize) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..end).rev() {
        match text(tokens, index) {
            "]" | ")" | "}" => depth = depth.saturating_add(1),
            "[" | "(" | "{" => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if depth == 0 {
            let hash = index.checked_sub(1)?;
            return (text(tokens, index) == "[" && text(tokens, hash) == "#").then_some(hash);
        }
    }
    None
}

/// The innermost function around the token at `at`.
pub(crate) fn owner(functions: &[Function], at: usize) -> Option<&Function> {
    let around = functions.iter().filter(|one| one.body.contains(&at));
    around.min_by_key(|one| one.body.len())
}
