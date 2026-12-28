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
    let code = strip_strings(body)?;
    let mentioned = re
        .captures_iter(&code)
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

/// Whether an oracle lets an error pass instead of refusing it: in an arm that matches every
/// variant, or by ending before it looked at the variant.
pub(crate) fn has_graceful_wildcard(body: &str) -> Result<bool, String> {
    let code = strip_strings(body)?;
    let arm = wildcard_regex(
        r"(?s)(?:^|[,{}|])\s*(?:_|[a-z][a-z0-9_]*)\s*(?:\bif\b[^=]*(?:==[^=]*)?)?=>\s*(\{\s*\}|\([^)]*\)|[^,}]*)",
    )?;
    let alternative = wildcard_regex(r"\|\s*_\s*\)")?;
    let early =
        wildcard_regex(r"\bif\s+(?:true|false)\b|\breturn\s*(?:;|\}|true\b|Ok\(\s*\(\s*\)\s*\))")?;
    let leaves = wildcard_regex(r"\breturn\s+Err\(|\bpanic!|\bunreachable!|\babort\(")?;
    let refuses = wildcard_regex(r"^(?:false\b|Err\(|prop_assert!\(false\b)|::fail\(")?;
    let refused = |action: &str| {
        let action = action.trim().trim_start_matches('{');
        let value = action.rsplit(';').next().unwrap_or_default().trim();
        leaves.is_match(action) || refuses.is_match(value)
    };
    let graceful = arm
        .captures_iter(&code)
        .filter_map(|found| found.get(1))
        .any(|action| !refused(action.as_str()));
    Ok(graceful || alternative.is_match(&code) || early.is_match(&code))
}

fn wildcard_regex(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("wildcard regex: {error}"))
}

/// What a string says is not code.
fn strip_strings(text: &str) -> Result<String, String> {
    let string =
        Regex::new(r#"(?s)"(?:[^"\\]|\\.)*""#).map_err(|error| format!("string regex: {error}"))?;
    Ok(string.replace_all(text, "\"\"").into_owned())
}

#[cfg(test)]
mod tests {
    include!("parser_tests.rs");
}
