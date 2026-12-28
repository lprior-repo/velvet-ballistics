mod check_hot_cold_driver;
mod check_test_ownership;
mod gate_fixture;
mod production_graph;

use check_test_ownership::{Token, lexer_tokens};
use production_graph::Source;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const HOT_CRATES: &[&str] = &["vb_core", "vb_runtime", "vb_storage", "vb_ipc"];
const COLD_MARKERS: &[&str] = &["diagnostic", "diagnostics"];
const MAPS: &[&str] = &["HashMap", "BTreeMap", "IndexMap"];
const CHANNELS: &[&str] = &["channel", "unbounded_channel", "unbounded"];
const CHANNEL_MODULES: &[&str] = &["mpsc", "crossbeam_channel", "flume", "async_channel"];
/// A key behind one of these is compared like the string itself.
const POINTERS: &[&str] = &["Arc", "Rc", "Box", "Cow"];

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Finding {
    rel_path: String,
    line_no: usize,
    class_id: &'static str,
    text: String,
}

fn is_cold_path(path: &str) -> bool {
    path.split(['/', '.', '_', '-'])
        .any(|token| COLD_MARKERS.contains(&token))
}

/// The class of the forbidden API whose use starts at this token.
fn class_at(tokens: &[Token], index: usize) -> Option<&'static str> {
    let word = |at: usize| tokens.get(at).map_or("", |token| token.text.as_str());
    let next = |by: usize| word(index.saturating_add(by));
    match word(index) {
        "print" | "println" | "eprint" | "eprintln" if next(1) == "!" => Some("FORMAT-PRINT-001"),
        "stdout" | "stderr" if next(1) == "(" => Some("FORMAT-PRINT-001"),
        "dbg" if next(1) == "!" => Some("FORMAT-DBG-001"),
        "serde_json" => Some("FORMAT-JSON-001"),
        "serde_saphyr" | "saphyr" | "saphyr_parser" => Some("FORMAT-YAML-001"),
        map if MAPS.contains(&map) && string_key(tokens, index) => Some("MAP-STRING-001"),
        // Behind `use mpsc::*` or `use mpsc as pipe` the name of the module is not at the call.
        name if CHANNEL_MODULES.contains(&name)
            && (next(1) == "as" || (next(1), next(3)) == (":", "*")) =>
        {
            Some("CHANNEL-UNBOUNDED-001")
        }
        name if CHANNELS.contains(&name) && names_channel(tokens, index) => {
            Some("CHANNEL-UNBOUNDED-001")
        }
        _ => None,
    }
}

/// `HashMap<String, _>`, `HashMap::<&'a str, _>` or `HashMap<std::sync::Arc<str>, _>`.
fn string_key(tokens: &[Token], index: usize) -> bool {
    let words = tokens.iter().map(|token| token.text.as_str());
    let mut key = words
        .skip(index.saturating_add(1))
        .skip_while(|text| *text == ":");
    if key.next() != Some("<") {
        return false;
    }
    let mut kept = Vec::new();
    for text in key.take_while(|text| *text != ",").take(32) {
        match text {
            ":" => drop(kept.pop()),
            "&" | "<" | ">" | "'" => {}
            text if POINTERS.contains(&text) => {}
            text => kept.push(text),
        }
    }
    matches!(kept.as_slice(), [.., "String" | "str"])
        && kept
            .iter()
            .rev()
            .skip(1)
            .all(|text| text.len() == 1 || *text == "static")
}

/// The name belongs to a channel module, in a path or in the braces of an import.
fn names_channel(tokens: &[Token], index: usize) -> bool {
    let before = tokens.get(..index).unwrap_or_default();
    let path = before.iter().rev().take_while(|token| {
        !matches!(
            token.text.as_str(),
            ";" | "}" | "(" | ")" | "=" | "." | "fn"
        )
    });
    path.map(|token| token.text.as_str())
        .any(|text| CHANNEL_MODULES.contains(&text))
}

fn findings(rel_path: &str, source: &Source) -> Vec<Finding> {
    let tokens = lexer_tokens(&source.text);
    let mut seen = BTreeSet::new();
    for (index, token) in tokens.iter().enumerate() {
        if source.is_test(token.start) {
            continue;
        }
        if let Some(class_id) = class_at(&tokens, index) {
            let line_no = source.line(token.start);
            let line = source
                .text
                .lines()
                .nth(line_no.saturating_sub(1))
                .unwrap_or_default();
            seen.insert(Finding {
                rel_path: rel_path.to_owned(),
                line_no,
                class_id,
                text: line.split_whitespace().collect::<Vec<_>>().join(" "),
            });
        }
    }
    seen.into_iter().collect()
}

fn load_allow_file(root: &Path) -> Result<BTreeSet<(String, String)>, String> {
    let allow_path = root.join("scripts/hot-cold-forbidden-apis.allow");
    if !allow_path.exists() {
        return Ok(BTreeSet::new());
    }
    let text = fs::read_to_string(&allow_path)
        .map_err(|error| format!("scripts/hot-cold-forbidden-apis.allow: unreadable: {error}"))?;
    text.lines()
        .enumerate()
        .try_fold(BTreeSet::new(), |mut acc, (index, line)| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return Ok(acc);
            }
            let parts = trimmed.split('|').collect::<Vec<_>>();
            if parts.len() != 6 {
                return Err(format!(
                    "MalformedException: scripts/hot-cold-forbidden-apis.allow:{} expected path|class|owner=...|reviewed_by=...|test=...|reason=...",
                    index.saturating_add(1)
                ));
            }
            if parts[0].contains('*') || !parts[0].starts_with("crates/") || !parts[0].ends_with(".rs") {
                return Err(format!(
                    "OverbroadException: scripts/hot-cold-forbidden-apis.allow:{} path must be exact crates/*/src/*.rs",
                    index.saturating_add(1)
                ));
            }
            if parts[1] == "ALL" || parts[1].contains('*') {
                return Err(format!(
                    "OverbroadException: scripts/hot-cold-forbidden-apis.allow:{} class must be exact",
                    index.saturating_add(1)
                ));
            }
            if !parts[2].starts_with("owner=")
                || !parts[3].starts_with("reviewed_by=")
                || !parts[4].starts_with("test=")
                || !parts[5].starts_with("reason=")
            {
                return Err(format!(
                    "MalformedException: scripts/hot-cold-forbidden-apis.allow:{} missing owner/reviewed_by/test/reason",
                    index.saturating_add(1)
                ));
            }
            acc.insert((parts[0].to_owned(), parts[1].to_owned()));
            Ok(acc)
        })
}

struct Scan {
    classified: Vec<String>,
    violations: Vec<Finding>,
    justified: Vec<Finding>,
}

fn scan(root: &Path) -> Result<Scan, String> {
    let allowed = load_allow_file(root)?;
    let graph = production_graph::load(root)?;
    let mut out = Scan {
        classified: Vec::new(),
        violations: Vec::new(),
        justified: Vec::new(),
    };
    for crate_name in HOT_CRATES {
        let mut hot = 0usize;
        for (path, source) in graph
            .production
            .iter()
            .filter(|(_, source)| source.crates.contains(*crate_name))
        {
            if is_cold_path(path) {
                out.classified.push(format!("ClassifiedPath|cold|{path}"));
                continue;
            }
            hot = hot.saturating_add(1);
            out.classified.push(format!("ClassifiedPath|hot|{path}"));
            let (justified, violations): (Vec<_>, Vec<_>) =
                findings(path, source).into_iter().partition(|found| {
                    allowed.contains(&(found.rel_path.clone(), found.class_id.to_owned()))
                });
            out.justified.extend(justified);
            out.violations.extend(violations);
        }
        if hot == 0 {
            return Err(format!("hot crate {crate_name} has no production source"));
        }
    }
    Ok(out)
}

fn main() {
    std::process::exit(check_hot_cold_driver::run());
}
