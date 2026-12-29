use std::fs;
use std::path::Path;

use crate::closure_evidence::checks::{is_integer_value, string_field};

fn exit_code_text(data: &serde_json::Map<String, serde_json::Value>) -> String {
    let Some(v) = data.get("exit_code") else {
        return String::new();
    };
    if !is_integer_value(v) {
        return String::new();
    }
    if v.is_i64() {
        return v.as_i64().map_or_else(String::new, |x| x.to_string());
    }
    v.as_u64().map_or_else(String::new, |x| x.to_string())
}

fn read_log_file(path: &Path) -> Result<String, String> {
    if !path.exists() {
        return Err(format!("missing file {}", path.display()));
    }
    if !path.is_file() {
        return Err(format!("is not a file {}", path.display()));
    }
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => return Err(format!("unreadable: {}", e)),
    };
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

fn is_line_boundary(prefix: &str) -> bool {
    prefix.is_empty() || prefix.ends_with('\n') || prefix.ends_with('\r')
}

fn is_binding_start(prefix: &str) -> bool {
    is_line_boundary(prefix)
        || prefix
            .strip_suffix("# provenance binding ")
            .is_some_and(is_line_boundary)
}

fn has_exact_binding(text: &str, expected: &str) -> bool {
    let Some((field, _)) = expected.split_once(':') else {
        return false;
    };
    let mut headers = binding_offsets(text, field);
    let Some(offset) = headers.next() else {
        return false;
    };
    headers.next().is_none()
        && text
            .get(offset..)
            .and_then(|tail| tail.strip_prefix(expected))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['\n', '\r']))
}

fn binding_offsets<'a>(text: &'a str, field: &str) -> impl Iterator<Item = usize> + 'a {
    let length = field.len();
    let label = format!("{field}:");
    text.match_indices(':').filter_map(move |(colon, _)| {
        let offset = colon.checked_sub(length)?;
        let prefix = text.get(..offset)?;
        (is_binding_start(prefix) && text.get(offset..)?.starts_with(&label)).then_some(offset)
    })
}

fn check_string_binding(row: usize, field: &str, val: &str, text: &str) -> Option<String> {
    let expected = format!("{}: {}", field, val);
    if has_exact_binding(text, &expected) {
        return None;
    }
    Some(format!(
        "manifest row {}: raw_log_path lacks provenance binding {}",
        row, expected
    ))
}

fn check_string_bindings(
    row: usize,
    data: &serde_json::Map<String, serde_json::Value>,
    text: &str,
) -> Vec<String> {
    [
        ("command", "command"),
        ("cwd", "cwd"),
        ("timestamp", "timestamp"),
    ]
    .iter()
    .filter_map(|(field, values)| match string_field(data, values) {
        Some(val) => check_string_binding(row, field, &val, text),
        None => Some(format!(
            "manifest row {}: raw_log_path lacks provenance binding {}: <missing>",
            row, field
        )),
    })
    .collect()
}

fn check_exit_code_binding(
    row: usize,
    data: &serde_json::Map<String, serde_json::Value>,
    text: &str,
) -> Option<String> {
    let exit_text = exit_code_text(data);
    if exit_text.is_empty() {
        return Some(format!(
            "manifest row {}: raw_log_path lacks provenance binding exit_code: <missing>",
            row
        ));
    }
    let expected = format!("exit_code: {}", exit_text);
    if has_exact_binding(text, &expected) {
        return None;
    }
    Some(format!(
        "manifest row {}: raw_log_path lacks provenance binding {}",
        row, expected
    ))
}

pub(crate) fn validate_raw_log(
    row_number: usize,
    data: &serde_json::Map<String, serde_json::Value>,
    path: &Path,
) -> Vec<String> {
    let text = match read_log_file(path) {
        Ok(t) => t,
        Err(msg) => return vec![format!("manifest row {}: raw_log_path {}", row_number, msg)],
    };
    if text
        .trim_matches(crate::source_text::legacy_whitespace)
        .is_empty()
    {
        return vec![format!(
            "manifest row {}: raw_log_path is empty {}",
            row_number,
            path.display()
        )];
    }
    validate_bindings(row_number, data, &text)
}

fn validate_bindings(
    row_number: usize,
    data: &serde_json::Map<String, serde_json::Value>,
    text: &str,
) -> Vec<String> {
    let mut failures = check_string_bindings(row_number, data, text);
    if let Some(failure) = check_exit_code_binding(row_number, data, text) {
        failures.push(failure);
    }
    for field in ["commit_sha", "tool_version", "bead_id", "status"] {
        if binding_offsets(text, field).next().is_some()
            && let Some(value) = string_field(data, field)
            && let Some(error) = check_string_binding(row_number, field, &value, text)
        {
            failures.push(error);
        }
    }
    if let Some(marker) = super::markers::find_rejected_marker(text) {
        failures.push(format!(
            "manifest row {row_number}: raw_log_path contains {marker}"
        ));
    }
    if exit_code_text(data) == "0"
        && let Some(reason) = test_output_failure(text)
    {
        failures.push(format!(
            "manifest row {row_number}: raw_log_path contains {reason}"
        ));
    }
    failures
}

fn test_output_failure(text: &str) -> Option<&'static str> {
    let mut pending = None;
    for raw in text.split(['\r', '\n']) {
        let line = raw.strip_prefix("stdout: ").unwrap_or(raw).trim();
        if line.starts_with("test result: FAILED") {
            return Some("failed test result");
        }
        if line.starts_with("test result: ok.") {
            if !complete_result(line, pending) {
                return Some("incomplete test result");
            }
            pending = None;
        } else if let Some(count) = line.strip_prefix("running ").and_then(|rest| {
            rest.strip_suffix(" tests")
                .or_else(|| rest.strip_suffix(" test"))
        }) && let Ok(total) = count.parse::<usize>()
        {
            if pending.is_some() {
                return Some("incomplete test result");
            }
            pending = Some(total);
        }
    }
    pending.is_some().then_some("incomplete test result")
}

fn complete_result(line: &str, expected: Option<usize>) -> bool {
    let Some(summary) = line.strip_prefix("test result: ok. ") else {
        return false;
    };
    let mut fields = summary.split(';').map(str::trim);
    let mut total = 0_usize;
    for label in [" passed", " failed", " ignored", " measured"] {
        let Some(field) = fields.next() else {
            return false;
        };
        let Some(count) = field
            .strip_suffix(label)
            .and_then(|v| v.parse::<usize>().ok())
        else {
            return false;
        };
        if label == " failed" && count != 0 {
            return false;
        }
        let Some(next) = total.checked_add(count) else {
            return false;
        };
        total = next;
    }
    expected.is_none_or(|count| count == total)
}
