use std::collections::BTreeSet;

pub fn get_context(lines: &[String], line_num: usize) -> Result<String, String> {
    let i = line_num
        .checked_sub(1)
        .ok_or_else(|| format!("line {} outside range 1-{}", line_num, lines.len()))?;
    if i >= lines.len() {
        return Err(format!("line {} outside range 1-{}", line_num, lines.len()));
    }
    let start = i.saturating_sub(3);
    let end = lines
        .len()
        .min(i.saturating_add(6).max(after_comment(lines, i)));
    let window = lines
        .get(start..end)
        .ok_or_else(|| format!("context window [{}..{}] invalid", start, end))?;
    Ok(window.join(" "))
}

/// A comment speaks of the item below it: the window reaches three lines past the comment.
fn after_comment(lines: &[String], line: usize) -> usize {
    let rest = lines.iter().skip(line).take(12);
    let comment = rest
        .take_while(|text| text.trim_start().starts_with("//"))
        .count();
    line.saturating_add(comment).saturating_add(3)
}

pub fn get_span(flines: &[String], a: u64, b: u64) -> Result<String, String> {
    let start = u64_to_usize(a)?;
    let end = u64_to_usize(b)?;
    let start_idx = start
        .checked_sub(1)
        .ok_or_else(|| "range start must be >= 1".to_string())?;
    if start_idx >= end {
        return Err("range start must be < end".to_string());
    }
    if end > flines.len() {
        return Err(format!(
            "range end {} exceeds file length {}",
            end,
            flines.len()
        ));
    }
    let span = flines
        .get(start_idx..end)
        .ok_or_else(|| format!("span range [{}..{}] invalid", start_idx, end))?;
    Ok(span.join("\n"))
}

pub fn line_number(val: u64) -> Result<usize, String> {
    u64_to_usize(val)
}

fn u64_to_usize(val: u64) -> Result<usize, String> {
    usize::try_from(val).map_err(|_| "range value too large".to_string())
}

fn extract_identifiers(text: &str) -> Vec<String> {
    text.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .filter(|token| !token.is_empty())
        .filter_map(|token| {
            let start = token
                .char_indices()
                .find(|&(_, ch)| ch.is_ascii_alphabetic() || ch == '_')
                .map(|(i, _)| i);
            start.and_then(|i| token.get(i..)).map(|s| s.to_string())
        })
        .collect()
}

/// Whether the context names one of `names`: by the whole name, or by every word of it.
pub fn names_one_of(names: &[String], context: &str, stop: &[&str]) -> bool {
    let strip = |word: String| {
        word.strip_prefix("Mirror")
            .map(|rest| rest.trim_start_matches('_').to_owned())
            .filter(|rest| !rest.is_empty())
            .unwrap_or(word)
    };
    let words = extract_identifiers(context)
        .into_iter()
        .map(|word| strip(word).to_lowercase())
        .collect::<BTreeSet<_>>();
    names
        .iter()
        .map(|name| name.to_lowercase())
        .filter(|name| name.len() > 2 && !stop.contains(&name.as_str()))
        .any(|name| {
            words.contains(&name)
                || name.contains('_') && name.split('_').all(|part| words.contains(part))
        })
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod tests;
