use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(super) fn parse_action_bindings(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut actions = BTreeMap::new();
    for (line_number, line) in text.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        let invalid = || {
            format!(
                "invalid TLA action binding at line {}",
                line_number.saturating_add(1)
            )
        };
        let &[model, action] = fields.as_slice() else {
            return Err(invalid());
        };
        if fields.iter().any(|field| field.is_empty()) {
            return Err(invalid());
        }
        if !action.chars().enumerate().all(|(index, character)| {
            if index == 0 {
                character.is_ascii_uppercase()
            } else {
                character.is_ascii_alphanumeric() || character == '_'
            }
        }) {
            return Err(format!("invalid TLA action name {action:?}"));
        }
        if actions
            .insert(model.to_owned(), action.to_owned())
            .is_some()
        {
            return Err(format!("duplicate TLA action binding for model {model}"));
        }
    }
    Ok(actions)
}

fn action_source(root: &Path, model: &str) -> Result<(String, String), String> {
    let relative = ["specs/tla", "specs"]
        .iter()
        .map(|directory| format!("{directory}/{model}.tla"))
        .find(|relative| root.join(relative).is_file())
        .ok_or_else(|| format!("transition model {model} has no TLA+ source"))?;
    let source = std::fs::read_to_string(root.join(&relative))
        .map_err(|error| format!("cannot read {relative}: {error}"))?;
    Ok((relative, source))
}

fn operator_name(header: &str) -> Option<&str> {
    let name = header.trim().split(['(', ' ', '\t']).next()?;
    let mut chars = name.chars();
    let first = chars.next()?;
    (first.is_ascii_alphabetic() || first == '_').then_some(())?;
    chars
        .all(|character| character.is_ascii_alphanumeric() || character == '_')
        .then_some(name)
}

fn definitions(source: &str) -> BTreeMap<String, String> {
    let mut definitions = BTreeMap::<String, String>::new();
    let mut current: Option<String> = None;
    for line in source.lines() {
        let line = line.split_once("\\*").map_or(line, |(code, _)| code);
        if line.trim() == "====" {
            break;
        }
        if line.trim_start() != line {
            if let Some(name) = &current {
                definitions.entry(name.clone()).and_modify(|body| {
                    body.push('\n');
                    body.push_str(line);
                });
            }
            continue;
        }
        if let Some((header, body)) = line.split_once("==")
            && let Some(name) = operator_name(header)
        {
            current = Some(name.to_owned());
            definitions.insert(name.to_owned(), body.to_owned());
        } else if let Some(name) = &current {
            definitions.entry(name.clone()).and_modify(|body| {
                body.push('\n');
                body.push_str(line);
            });
        }
    }
    definitions
}

fn identifiers(expression: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut chars = expression.char_indices().peekable();
    let mut quoted = false;
    while let Some((index, character)) = chars.next() {
        if character == '"' {
            quoted = !quoted;
            continue;
        }
        if quoted {
            continue;
        }
        if character == '\\' && chars.peek().is_some_and(|(_, next)| *next == '*') {
            break;
        }
        if character.is_ascii_alphabetic() {
            let mut end = index.saturating_add(character.len_utf8());
            while let Some((next_index, next)) = chars.peek().copied() {
                if !next.is_ascii_alphanumeric() && next != '_' {
                    break;
                }
                end = next_index.saturating_add(next.len_utf8());
                chars.next();
            }
            if let Some(name) = expression.get(index..end) {
                found.insert(name.to_owned());
            }
        }
    }
    found
}

fn action_in_next(source: &str, action: &str) -> bool {
    fn reaches(
        definitions: &BTreeMap<String, String>,
        current: &str,
        action: &str,
        seen: &mut BTreeSet<String>,
    ) -> bool {
        if current == action {
            return true;
        }
        if !seen.insert(current.to_owned()) {
            return false;
        }
        definitions
            .get(current)
            .into_iter()
            .flat_map(|body| identifiers(body))
            .any(|name| {
                definitions.contains_key(&name) && reaches(definitions, &name, action, seen)
            })
    }

    let definitions = definitions(source);
    definitions.contains_key("Next") && reaches(&definitions, "Next", action, &mut BTreeSet::new())
}

pub(super) fn require_next_action(root: &Path, model: &str, action: &str) -> Result<(), String> {
    let (path, source) = action_source(root, model)?;
    let declared = definitions(&source);
    if !declared.contains_key(action) {
        return Err(format!(
            "TLA action binding {model}.{action} does not name an operator in {path}"
        ));
    }
    if action_in_next(&source, action) {
        Ok(())
    } else {
        Err(format!(
            "TLA action binding {model}.{action} is not reachable from Next in {path}"
        ))
    }
}

#[cfg(test)]
#[path = "discovery.rs"]
mod discovery;
