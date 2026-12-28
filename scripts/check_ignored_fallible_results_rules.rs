//! The shapes in which code throws the error of a fallible call away.
use super::check_test_ownership::{Token, starts_with as starts};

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
    "sync_",
    "try_from_parts",
    "try_",
    "write_",
];
const FALLIBLE_WORDS: &[&str] = &["send", "recv", "write", "to_allocvec"];
/// What a branch holds when it does nothing with an error, or reports it as a success.
const NOTHING: &[&[&str]] = &[
    &[],
    &["(", ")"],
    &["return"],
    &["Ok", "(", "(", ")", ")"],
    &["return", "Ok", "(", "(", ")", ")"],
];

type Rule = fn(&[Token], usize) -> bool;

pub(crate) const RULES: &[(&str, Rule)] = &[
    ("DISCARD-001", bare_call),
    ("DISCARD-002", unread_result),
    ("DISCARD-003", error_turned_to_none),
    ("DISCARD-004", error_branch_does_nothing),
    ("DISCARD-005", dropped),
    ("DISCARD-006", lint_switched_off),
];

fn text(tokens: &[Token], at: usize) -> &str {
    tokens.get(at).map_or("", |token| token.text.as_str())
}

fn before(tokens: &[Token], at: usize) -> &str {
    at.checked_sub(1).map_or("", |at| text(tokens, at))
}

fn is_fallible_call(tokens: &[Token], index: usize) -> bool {
    let name = text(tokens, index);
    let next = index.saturating_add(1);
    let called = text(tokens, next) == "("
        || text(tokens, next) == ":" && text(tokens, next.saturating_add(2)) == "<";
    let matches =
        FALLIBLE_WORDS.contains(&name) || FALLIBLE.iter().any(|prefix| name.starts_with(prefix));
    let conversion = name == "try_into" || name.starts_with("try_from") && name != "try_from_parts";
    called && before(tokens, index) != "fn" && matches && !conversion
}

/// The first of `stops` outside every bracket, or the bracket that closes around `start`.
fn end_at(tokens: &[Token], start: usize, stops: &[&str]) -> usize {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        let word = token.text.as_str();
        if depth == 0 && stops.contains(&word) {
            return index;
        }
        match word {
            "(" | "[" | "{" => depth = depth.saturating_add(1),
            ")" | "]" | "}" if depth == 0 => return index,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    tokens.len()
}

fn statement_end(tokens: &[Token], start: usize) -> usize {
    end_at(tokens, start, &[";"])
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

/// Whether a `?` passes on the error of the call at `index`. One on an argument of the call,
/// or on another argument beside it, does not.
fn propagated(tokens: &[Token], index: usize) -> bool {
    let (mut depth, mut angles, mut beside) = (0usize, 0usize, false);
    for (at, token) in tokens.iter().enumerate().skip(index.saturating_add(1)) {
        match token.text.as_str() {
            "<" if angles > 0 || before(tokens, at) == ":" => angles = angles.saturating_add(1),
            ">" if angles > 0 && before(tokens, at) != "-" => angles = angles.saturating_sub(1),
            "(" | "[" | "{" => depth = depth.saturating_add(1),
            ")" | "]" | "}" if depth == 0 => beside = false,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 && angles == 0 => beside = true,
            "?" if depth == 0 && !beside => return true,
            _ => {}
        }
    }
    false
}

fn throws_away(tokens: &[Token]) -> bool {
    (0..tokens.len()).any(|at| is_fallible_call(tokens, at) && !propagated(tokens, at))
}

/// `let _ = f();`, `_ = f();`, or `let _outcome = f();` with the name never read again.
fn unread_result(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    let end = statement_end(tokens, index);
    let assigned = starts(tail, &["_", "="])
        && text(tail, 2) != ">"
        && matches!(before(tokens, index), "" | ";" | "{" | "}" | ">");
    let name = text(tail, 1);
    if !assigned && !(starts(tail, &["let"]) && name.starts_with('_')) {
        return false;
    }
    let statement = slice(tokens, index, end);
    let select_arm = assigned && text(tokens, end) != ";" && has_arrow(statement);
    let later = slice(tokens, end, end_at(tokens, end, &[]));
    let read = !assigned && name != "_" && has(later, name);
    !select_arm && !read && throws_away(statement)
}

/// `=>` outside every bracket: the pattern of a `select!` arm stands in front of it.
fn has_arrow(statement: &[Token]) -> bool {
    let mut from = 0usize;
    while from < statement.len() {
        let at = end_at(statement, from, &["="]);
        if text(statement, at.saturating_add(1)) == ">" {
            return true;
        }
        from = at.saturating_add(1);
    }
    false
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
    let from = expression_start(slice(tokens, 0, index));
    let expression = slice(tokens, from, index);
    let statement = text(tail, 4) == ";" && !has(expression, "=") && !has(expression, "return");
    converts && (calls_fallible(expression) || statement)
}

/// `Err(_) => {}`, `if let Err(_) = f() {}`, `if f().is_err() {}` and `match f() { .., _ => {} }`.
fn error_branch_does_nothing(tokens: &[Token], index: usize) -> bool {
    let tail = slice(tokens, index, tokens.len());
    if starts(tail, &["match"]) {
        return wildcard_does_nothing(tail);
    }
    if starts(tail, &[".", "is_err", "(", ")", "{"]) || starts(tail, &[".", "is_ok", "(", ")", "{"])
    {
        let asked = slice(tokens, expression_start(slice(tokens, 0, index)), index);
        return calls_fallible(asked) && does_nothing(slice(tail, 4, tail.len()));
    }
    let unread = text(tail, 2).starts_with('_') || starts(slice(tail, 2, tail.len()), &[".", "."]);
    let close = end_at(tail, 2, &[]);
    if !starts(tail, &["Err", "("]) || !unread {
        return false;
    }
    let equals = end_at(tail, close.saturating_add(1), &["=", ";", "{"]);
    let arm = starts(slice(tail, equals, tail.len()), &["=", ">"]);
    let body = if arm {
        equals.saturating_add(2)
    } else {
        end_at(tail, equals, &["{", ";"])
    };
    text(tail, equals) == "="
        && (arm || before(tail, body) != "else")
        && does_nothing(slice(tail, body, tail.len()))
}

/// Whether the branch that starts here, in braces or not, ignores what it was reached for.
fn does_nothing(branch: &[Token]) -> bool {
    let braced = text(branch, 0) == "{";
    let body = if braced {
        slice(branch, 1, end_at(branch, 1, &[]))
    } else {
        slice(branch, 0, end_at(branch, 0, &[","]))
    };
    let words = body.iter().map(|token| token.text.as_str());
    let words = words.collect::<Vec<_>>();
    let words = words.strip_suffix(&[";"]).unwrap_or(&words);
    NOTHING.contains(&words)
}

/// `match f() { Ok(()) => .., _ => {} }` without an arm that takes every other error.
fn wildcard_does_nothing(tail: &[Token]) -> bool {
    let open = end_at(tail, 1, &["{"]);
    if text(tail, open) != "{" || !throws_away(slice(tail, 1, open)) {
        return false;
    }
    let arms = slice(tail, open.saturating_add(1), tail.len());
    let end = end_at(arms, 0, &[]);
    let mut at = 0usize;
    while at < end {
        let arm = slice(arms, at, end);
        let name = text(arm, 2);
        let every_error = starts(arm, &["Err", "("])
            && name.starts_with(|first: char| first.is_ascii_lowercase())
            && text(arm, 3) == ")"
            && text(arm, 4) == "=";
        if every_error {
            return false;
        }
        if starts(arm, &["_", "=", ">"]) {
            return does_nothing(slice(arm, 3, arm.len()));
        }
        at = at.saturating_add(arm_length(arm));
    }
    false
}

fn arm_length(arm: &[Token]) -> usize {
    let mut at = end_at(arm, 0, &["="]);
    while at < arm.len() && text(arm, at.saturating_add(1)) != ">" {
        at = end_at(arm, at.saturating_add(1), &["="]);
    }
    let body = at.saturating_add(2);
    let end = if text(arm, body) == "{" {
        end_at(arm, body.saturating_add(1), &[]).saturating_add(1)
    } else {
        end_at(arm, body, &[","])
    };
    end.saturating_add(usize::from(text(arm, end) == ","))
        .max(1)
}

fn dropped(tokens: &[Token], index: usize) -> bool {
    let inside = index.saturating_add(2);
    starts(slice(tokens, index, tokens.len()), &["drop", "("])
        && !matches!(before(tokens, index), "." | "fn")
        && calls_fallible(slice(tokens, inside, statement_end(tokens, inside)))
}

/// `try_x();` as a statement of its own.
fn bare_call(tokens: &[Token], index: usize) -> bool {
    let name = text(tokens, index);
    let end = statement_end(tokens, index);
    let statement_start = (0..=index)
        .rev()
        .find(|at| matches!(text(tokens, *at), ";" | "{" | "}"))
        .map_or(0, |at| at.saturating_add(1));
    let statement = slice(tokens, statement_start, end);
    let journal_call = name.starts_with("flush");
    let simple = !["?", "=", "|", "return", "."]
        .iter()
        .any(|word| has(statement, word));
    let journal_statement = journal_call
        && !has(statement, "let")
        && !has(statement, "=")
        && !has(statement, "?")
        && !has(statement, "return");
    text(tokens, end) == ";"
        && (simple || journal_statement)
        && (journal_call || name.starts_with("try_") || name.starts_with("fallible"))
        && is_fallible_call(tokens, index)
        && !propagated(tokens, index)
}

fn lint_switched_off(tokens: &[Token], index: usize) -> bool {
    let end = statement_end(tokens, index.saturating_add(2));
    let front = slice(tokens, index.saturating_sub(4), index);
    !starts(front, &["cfg_attr", "(", "test", ","])
        && starts(slice(tokens, index, tokens.len()), &["allow", "("])
        && ["unused_must_use", "let_underscore_must_use"]
            .iter()
            .any(|lint| has(slice(tokens, index, end), lint))
}
