//! The conditions under which the tests of a file are compiled.
use super::check_test_integrity_assertions::{arguments, join, scopes, starts};
use super::check_test_integrity_paths::is_test_path;
use super::check_test_ownership::{Token, lexer_tokens};
use std::collections::BTreeMap;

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
    let attr = if starts(tail, &["#", "!", "["]) {
        tail.get(3..)?
    } else if starts(tail, &["#", "["]) {
        tail.get(2..)?
    } else {
        return None;
    };
    let parts = arguments(attr, 1)?;
    if starts(attr, &["cfg_attr", "("]) {
        let gates = parts.iter().skip(1).any(|part| {
            part.windows(2)
                .any(|pair| pair.iter().map(String::as_str).eq(["cfg", "("]))
        });
        return gates.then(|| format!("cfg_attr ( {} )", join(&parts.concat())));
    }
    if !starts(attr, &["cfg", "("]) {
        return None;
    }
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
