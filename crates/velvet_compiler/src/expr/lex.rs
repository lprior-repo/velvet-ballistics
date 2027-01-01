use super::parse::{Check, LIMIT, SYNTAX};

const RECEIVERS: [&str; 6] = [
    ".filter(",
    ".map(",
    ".all(",
    ".exists(",
    ".exists_one(",
    ".size()",
];

pub(super) fn tokens(mut text: &str) -> Check<Vec<&str>> {
    if text.is_empty() || text.len() > 16_384 || text.chars().any(char::is_control) {
        return Err(LIMIT);
    }
    let mut out = Vec::new();
    let mut depth = 0_usize;
    while !text.is_empty() {
        let token = next(text)?;
        if token.ends_with('(') || matches!(token, "[" | "{") {
            depth = depth.checked_add(1).ok_or(LIMIT)?;
        } else if matches!(token, ")" | "]" | "}") {
            depth = depth.checked_sub(1).ok_or(SYNTAX)?;
        }
        if depth > 32 || (token == ".size()" && depth == 32) || out.len() >= 4096 {
            return Err(LIMIT);
        }
        text = text.strip_prefix(token).ok_or(SYNTAX)?;
        out.push(token);
    }
    if depth != 0 {
        return Err(SYNTAX);
    }
    Ok(out)
}

fn next(text: &str) -> Check<&str> {
    let first = text.as_bytes().first().ok_or(SYNTAX)?;
    match first {
        b'"' => quoted(text),
        b'0'..=b'9' => numeral(text),
        b'a'..=b'z' => name(text),
        _ => symbol(text),
    }
}

fn symbol(text: &str) -> Check<&str> {
    for token in RECEIVERS
        .into_iter()
        .chain(["|>", "==", "!=", "<=", ">=", "&&", "||"])
    {
        if text.starts_with(token) {
            return Ok(token);
        }
    }
    let sym = text.get(..1).ok_or(SYNTAX)?;
    if "{}=[](),.?:+-*/%!<>".contains(sym) {
        return Ok(sym);
    }
    Err(SYNTAX)
}

fn numeral(text: &str) -> Check<&str> {
    let n = text.bytes().take_while(u8::is_ascii_digit).count();
    if n > 64 {
        return Err(LIMIT);
    }
    if n > 1 && text.starts_with('0') {
        return Err(SYNTAX);
    }
    if let Some(rest) = text.get(n..).and_then(|s| s.strip_prefix('.')) {
        let frac = rest.bytes().take_while(u8::is_ascii_digit).count();
        if frac > 0 {
            let len = n
                .checked_add(1)
                .and_then(|v| v.checked_add(frac))
                .ok_or(LIMIT)?;
            if len > 64 {
                return Err(LIMIT);
            }
            return text.get(..len).ok_or(SYNTAX);
        }
    }
    text.get(..n).ok_or(SYNTAX)
}

fn name(text: &str) -> Check<&str> {
    let n = text
        .bytes()
        .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
        .count();
    let name = text.get(..n).ok_or(SYNTAX)?;
    if n > 64 || name.ends_with("__") {
        return Err(SYNTAX);
    }
    Ok(name)
}

fn quoted(text: &str) -> Check<&str> {
    let mut escape = false;
    for (i, byte) in text.bytes().enumerate().skip(1) {
        if escape {
            decode(char::from(byte))?;
            escape = false;
        } else if byte == b'"' {
            return text.get(..=i).ok_or(SYNTAX);
        } else if byte == b'\\' {
            escape = true;
        } else if byte.is_ascii_control() {
            return Err(SYNTAX);
        }
    }
    Err(SYNTAX)
}

fn decode(c: char) -> Check<char> {
    match c {
        '"' | '\\' => Ok(c),
        'n' => Ok('\n'),
        'r' => Ok('\r'),
        't' => Ok('\t'),
        _ => Err(SYNTAX),
    }
}

pub(super) fn unquote(token: &str) -> Check<String> {
    let body = token
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .ok_or(SYNTAX)?;
    let mut value = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        let ch = if c == '\\' {
            decode(chars.next().ok_or(SYNTAX)?)?
        } else {
            c
        };
        value.push(ch);
    }
    Ok(value)
}
