use regex::Regex;
use std::ops::ControlFlow;

pub(crate) fn strip_comments(text: &str) -> Result<String, String> {
    let block_re =
        Regex::new(r"(?s)/\*.*?\*/").map_err(|e| format!("block comment regex: {}", e))?;
    let line_re = Regex::new(r"(?m)//[^\n]*").map_err(|e| format!("line comment regex: {}", e))?;

    let after_block = block_re.replace_all(text, "");
    Ok(line_re.replace_all(&after_block, "").to_string())
}

pub(crate) fn extract_enum_body(text: &str, enum_name: &str) -> Result<Option<String>, String> {
    let escaped = regex::escape(enum_name);
    let pattern = format!(r"\benum\s+{}\s*\{{", escaped);
    let re = Regex::new(&pattern).map_err(|e| format!("enum regex: {}", e))?;

    let capture = re.find(text);
    match capture {
        None => Ok(None),
        Some(cap) => {
            let after = cap
                .end()
                .checked_sub(1)
                .ok_or_else(|| "enum marker has no opening brace".to_string())?;
            let suffix = text
                .get(after..)
                .ok_or_else(|| "enum body past end of file".to_string())?;
            let body = extract_matching_brace_body(suffix)?;
            Ok(Some(body))
        }
    }
}

pub(crate) fn extract_function_body(
    text: &str,
    function_name: &str,
) -> Result<Option<String>, String> {
    let escaped = regex::escape(function_name);
    let pattern = format!(r"\bfn\s+{}\s*(?:<[^>]*>)?\(", escaped);
    let re = Regex::new(&pattern).map_err(|e| format!("function regex: {}", e))?;

    let capture = re.find(text);
    match capture {
        None => Ok(None),
        Some(cap) => {
            let after = cap.end();
            let suffix = text
                .get(after..)
                .ok_or_else(|| "function body past end of file".to_string())?;
            let body = extract_matching_brace_body(suffix)?;
            Ok(Some(body))
        }
    }
}

fn extract_matching_brace_body(text: &str) -> Result<String, String> {
    let open = text
        .find('{')
        .ok_or_else(|| "No opening brace found".to_string())?;
    let start = open
        .checked_add(1)
        .ok_or_else(|| "Opening brace offset overflow".to_string())?;
    let body = text
        .get(start..)
        .ok_or_else(|| "Opening brace past end of string".to_string())?;
    match body.char_indices().try_fold(1_u32, brace_step) {
        ControlFlow::Break(end) => body
            .get(..end?)
            .map(str::to_owned)
            .ok_or_else(|| "body range past end of string".to_string()),
        ControlFlow::Continue(_) => Err("No matching closing brace found".to_string()),
    }
}

fn brace_step(depth: u32, (offset, ch): (usize, char)) -> ControlFlow<Result<usize, String>, u32> {
    match ch {
        '{' => match depth.checked_add(1) {
            Some(next) => ControlFlow::Continue(next),
            None => ControlFlow::Break(Err("Brace depth overflow".to_string())),
        },
        '}' => match depth.checked_sub(1) {
            Some(0) => ControlFlow::Break(Ok(offset)),
            Some(next) => ControlFlow::Continue(next),
            None => ControlFlow::Break(Err("Brace depth underflow".to_string())),
        },
        _ => ControlFlow::Continue(depth),
    }
}

/// The names of all variants, read by the Rust parser: text that is not an enum body is an error.
pub(crate) fn extract_enum_variants(body: &str) -> Result<Vec<String>, String> {
    let body = body.replace(
        [
            '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{1f}', '\u{85}', '\u{2028}',
            '\u{2029}',
        ],
        "\n",
    );
    let item = syn::parse_str::<syn::ItemEnum>(&format!("enum Parsed {{ {body} }}"))
        .map_err(|error| format!("enum body does not parse: {error}"))?;
    let names = item
        .variants
        .iter()
        .map(|variant| variant.ident.to_string());
    Ok(names.fold(Vec::new(), append_unique))
}

pub(crate) fn find_mentioned_variants(body: &str, type_name: &str) -> Result<Vec<String>, String> {
    let escaped = regex::escape(type_name);
    let pattern = format!(r"\b{}::([A-Z][A-Za-z0-9_]*)\b", escaped);
    let re = Regex::new(&pattern).map_err(|e| format!("mention regex: {}", e))?;
    let mentioned = re
        .captures_iter(body)
        .filter_map(|cap| cap.get(1).map(|name| name.as_str().to_owned()))
        .fold(Vec::new(), append_unique);
    Ok(mentioned)
}

fn append_unique(mut names: Vec<String>, name: String) -> Vec<String> {
    if !names.contains(&name) {
        names.push(name);
    }
    names
}

/// Whether an arm that matches every variant lets the error pass instead of refusing it.
pub(crate) fn has_graceful_wildcard(body: &str) -> Result<bool, String> {
    const REFUSALS: [&str; 7] = [
        "panic!",
        "unreachable!",
        "abort(",
        "Err(",
        "fail",
        "false",
        "prop_assert!(false",
    ];
    let regex = |pattern| Regex::new(pattern).map_err(|error| format!("wildcard regex: {error}"));
    let arm = regex(
        r"(?s)(?:^|[,{}|])\s*(?:_|[a-z][a-z0-9_]*)\s*(?:\bif\b[^=]*(?:==[^=]*)?)?=>\s*(\{\s*\}|\([^)]*\)|[^,}]*)",
    )?;
    let alternative = regex(r"\|\s*_\s*\)")?;
    let passes = |text: &str| !REFUSALS.iter().any(|refusal| text.contains(refusal));
    let graceful = arm
        .captures_iter(body)
        .filter_map(|found| found.get(1))
        .any(|action| passes(action.as_str()));
    Ok(graceful || alternative.is_match(body))
}

#[cfg(test)]
mod tests {
    include!("parser_tests.rs");
}
