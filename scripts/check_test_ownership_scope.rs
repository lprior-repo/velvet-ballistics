use super::*;

const ITEMS: &[&str] = &[
    "async",
    "const",
    "enum",
    "extern",
    "fn",
    "impl",
    "macro_rules",
    "mod",
    "static",
    "struct",
    "trait",
    "type",
    "union",
    "unsafe",
    "use",
];
const BLOCKS: &[&str] = &["{", "for", "if", "loop", "match", "while"];

pub(crate) fn starts(tokens: &[Token], wanted: &[&str]) -> bool {
    tokens.len() >= wanted.len()
        && tokens
            .iter()
            .zip(wanted)
            .all(|(token, text)| token.text == *text)
}

/// The last token of what an attribute group ending before `start` applies to: an item or a
/// block up to its closing brace or `;`, and a field, variant, arm or statement up to its own end.
pub(crate) fn owned_end(tokens: &[Token], start: usize) -> usize {
    let first = after_visibility(tokens, after_attributes(tokens, start));
    let word = tokens.get(first).map_or("", |token| token.text.as_str());
    if ITEMS.contains(&word) || BLOCKS.contains(&word) {
        return item_end(tokens, first);
    }
    part_end(tokens, first)
}

fn after_attributes(tokens: &[Token], start: usize) -> usize {
    let mut at = start;
    while starts(tokens.get(at..).unwrap_or_default(), &["#", "["]) {
        let Some(close) = closing(tokens, at.saturating_add(1), "[", "]") else {
            break;
        };
        at = close.saturating_add(1);
    }
    at
}

fn after_visibility(tokens: &[Token], start: usize) -> usize {
    let tail = tokens.get(start..).unwrap_or_default();
    if !starts(tail, &["pub"]) {
        return start;
    }
    let next = start.saturating_add(1);
    if starts(tail, &["pub", "("]) {
        return closing(tokens, next, "(", ")").map_or(next, |close| close.saturating_add(1));
    }
    next
}

fn item_end(tokens: &[Token], first: usize) -> usize {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(first) {
        match token.text.as_str() {
            "(" | "[" => depth = depth.saturating_add(1),
            ")" | "]" => depth = depth.saturating_sub(1),
            "{" if depth == 0 => return closing_brace(tokens, index).unwrap_or(first),
            ";" if depth == 0 => return index,
            _ => {}
        }
    }
    first
}

fn part_end(tokens: &[Token], first: usize) -> usize {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(first) {
        let tail = tokens.get(index..).unwrap_or_default();
        match token.text.as_str() {
            "=" if depth == 0 && starts(tail, &["=", ">", "{"]) => {
                return closing_brace(tokens, index.saturating_add(2)).unwrap_or(first);
            }
            "(" | "[" | "{" => depth = depth.saturating_add(1),
            ")" | "]" | "}" if depth == 0 => return index.saturating_sub(1),
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," | ";" if depth == 0 => return index,
            _ => {}
        }
    }
    first
}

pub(crate) fn closing_brace(tokens: &[Token], open: usize) -> Option<usize> {
    closing(tokens, open, "{", "}")
}

pub(crate) fn closing(tokens: &[Token], open: usize, opener: &str, closer: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        if token.text == opener {
            depth = depth.saturating_add(1);
        } else if token.text == closer {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

/// Whether an inner attribute at the top keeps the whole file out of production.
pub(crate) fn leading_file_cfg_test(lexed: &[Token]) -> bool {
    let mut at = 0usize;
    while starts(lexed.get(at..).unwrap_or_default(), &["#", "!", "["]) {
        let open = at.saturating_add(2);
        let predicate = lexed.get(open.saturating_add(3)..).unwrap_or_default();
        if starts(lexed.get(open..).unwrap_or_default(), &["[", "cfg", "("])
            && never_in_production(predicate, 8)
        {
            return true;
        }
        let Some(close) = closing(lexed, open, "[", "]") else {
            return false;
        };
        at = close.saturating_add(1);
    }
    false
}

/// The number of tokens of the outer attribute that starts here.
pub(crate) fn attribute(tokens: &[Token]) -> Option<usize> {
    if !starts(tokens, &["#", "["]) {
        return None;
    }
    closing(tokens, 1, "[", "]").and_then(|close| close.checked_add(1))
}

/// Whether the attribute keeps its item out of every production build.
pub(crate) fn is_test_attribute(tokens: &[Token]) -> bool {
    starts(tokens, &["#", "[", "test", "]"])
        || starts(tokens, &["#", "[", "kani", ":", ":", "proof"])
        || starts(tokens, &["#", "[", "tokio", ":", ":", "test"])
        || starts(tokens, &["#", "[", "cfg", "("])
            && tokens
                .get(4..)
                .is_some_and(|predicate| never_in_production(predicate, 8))
}

/// `test`, `kani`, `loom` and `miri` never hold in a shipped build: `all` needs one such part, `any` only such parts.
fn never_in_production(predicate: &[Token], levels: usize) -> bool {
    let Some(rest) = levels.checked_sub(1) else {
        return false;
    };
    let word = predicate.first().map_or("", |token| token.text.as_str());
    let is_call = predicate.get(1).is_some_and(|token| token.text == "(");
    let parts = || arguments(predicate.get(1..).unwrap_or_default());
    match (word, is_call) {
        ("test" | "kani" | "loom" | "miri", false) => true,
        ("all", true) => parts().iter().any(|part| never_in_production(part, rest)),
        ("any", true) => {
            let parts = parts();
            !parts.is_empty() && parts.iter().all(|part| never_in_production(part, rest))
        }
        _ => false,
    }
}

fn arguments(tokens: &[Token]) -> Vec<&[Token]> {
    let Some(close) = closing(tokens, 0, "(", ")") else {
        return Vec::new();
    };
    let mut depth = 0usize;
    let mut from = 1usize;
    let mut out = Vec::new();
    for (index, token) in tokens.iter().enumerate().take(close).skip(1) {
        match token.text.as_str() {
            "(" => depth = depth.saturating_add(1),
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                out.extend(tokens.get(from..index));
                from = index.saturating_add(1);
            }
            _ => {}
        }
    }
    out.extend(tokens.get(from..close));
    out.retain(|part| !part.is_empty());
    out
}

/// Whether a condition holds in every build or in none. Nothing if that depends on the build.
pub(crate) fn constant(predicate: &[Token], levels: usize) -> Option<bool> {
    let rest = levels.checked_sub(1)?;
    let word = predicate.first().map_or("", |token| token.text.as_str());
    let inside = predicate.get(1..).unwrap_or_default();
    let parts = arguments(inside);
    let mut values = parts.iter().map(|part| constant(part, rest));
    match (word, starts(inside, &["("])) {
        ("true", false) => Some(true),
        ("false", false) => Some(false),
        ("not", true) => values.next().flatten().map(|value| !value),
        ("any", true) => decided(values, true),
        ("all", true) => decided(values, false),
        _ => None,
    }
}

/// One part with the value `wins` decides, and so do parts that all have the other value.
fn decided(values: impl Iterator<Item = Option<bool>>, wins: bool) -> Option<bool> {
    let values = values.collect::<Vec<_>>();
    if values.contains(&Some(wins)) {
        return Some(wins);
    }
    let open = values.contains(&None);
    (!open).then_some(!wins)
}
