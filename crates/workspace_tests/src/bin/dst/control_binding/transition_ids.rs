use super::census::Binding;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const VERIFICATION_SET: &str = include_str!("../required.txt");
const ACTION_BINDINGS: &str = include_str!("../transition_actions.tsv");

#[derive(Clone, Debug, Eq, PartialEq)]
struct Entry {
    id: String,
    source_id: String,
    census_key: String,
    model: String,
    action: String,
    verification: String,
}

fn stable_id(source_id: &str) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(b"velvet-ballistics/dst-transition/v1\0");
    hash.update(source_id.as_bytes());
    format!("VB-DST-{}", hash.finalize().to_hex())
}

fn parse_action_bindings(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut actions = BTreeMap::new();
    for (line_number, line) in text.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 2 || fields.iter().any(|field| field.is_empty()) {
            return Err(format!(
                "invalid TLA action binding at line {}",
                line_number + 1
            ));
        }
        let [model, action] = [fields[0], fields[1]];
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
            let mut end = index + character.len_utf8();
            while let Some((next_index, next)) = chars.peek().copied() {
                if !next.is_ascii_alphanumeric() && next != '_' {
                    break;
                }
                end = next_index + next.len_utf8();
                chars.next();
            }
            found.insert(expression[index..end].to_owned());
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

fn require_next_action(root: &Path, model: &str, action: &str) -> Result<(), String> {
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

fn registry(
    root: &Path,
    production: &[Binding],
    actions: &BTreeMap<String, String>,
) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::with_capacity(production.len());
    for binding in production {
        let action = actions.get(&binding.model).ok_or_else(|| {
            format!(
                "production transition {} has no TLA action binding for model {}",
                binding.source_id, binding.model
            )
        })?;
        require_next_action(root, &binding.model, action)?;
        entries.push(Entry {
            id: stable_id(&binding.source_id),
            source_id: binding.source_id.clone(),
            census_key: binding.census_key.clone(),
            model: binding.model.clone(),
            action: action.clone(),
            verification: binding.verification.clone(),
        });
    }
    Ok(entries)
}

fn validate(
    root: &Path,
    production: &[Binding],
    entries: &[Entry],
    actions: &BTreeMap<String, String>,
    required: &str,
) -> Result<(), String> {
    let mut expected = BTreeMap::new();
    let expected_models: BTreeSet<_> = production
        .iter()
        .map(|binding| binding.model.as_str())
        .collect();
    let configured_models: BTreeSet<_> = actions.keys().map(String::as_str).collect();
    if expected_models != configured_models {
        return Err(format!(
            "TLA action bindings do not match census models; missing: {:?}; unused: {:?}",
            expected_models
                .difference(&configured_models)
                .copied()
                .collect::<Vec<_>>(),
            configured_models
                .difference(&expected_models)
                .copied()
                .collect::<Vec<_>>()
        ));
    }
    for binding in production {
        if expected
            .insert(binding.source_id.as_str(), binding)
            .is_some()
        {
            return Err(format!(
                "production transition {} has more than one census binding",
                binding.source_id
            ));
        }
    }
    let mut found = BTreeSet::new();
    let mut stable_ids = BTreeSet::new();
    for entry in entries {
        let Some(binding) = expected.get(entry.source_id.as_str()) else {
            return Err(format!(
                "transition registry contains undiscovered production function {}",
                entry.source_id
            ));
        };
        if !found.insert(entry.source_id.as_str()) {
            return Err(format!(
                "production transition {} has duplicate source bindings",
                entry.source_id
            ));
        }
        if !stable_ids.insert(entry.id.as_str()) {
            return Err(format!("stable transition id {} is duplicated", entry.id));
        }
        if entry.id != stable_id(&entry.source_id) {
            return Err(format!(
                "production transition {} has an invalid stable id {}",
                entry.source_id, entry.id
            ));
        }
        if entry.model != binding.model {
            return Err(format!(
                "transition {} binds model {}, but census binds {}",
                entry.id, entry.model, binding.model
            ));
        }
        if entry.census_key != binding.census_key {
            return Err(format!(
                "transition {} binds census row {}, but source belongs to {}",
                entry.id, entry.census_key, binding.census_key
            ));
        }
        if actions.get(&entry.model) != Some(&entry.action) {
            return Err(format!(
                "transition {} binds missing TLA+ action {}.{}",
                entry.id, entry.model, entry.action
            ));
        }
        require_next_action(root, &entry.model, &entry.action)?;
        if entry.verification != binding.verification
            || !required.lines().any(|name| name == entry.verification)
        {
            return Err(format!(
                "transition {} has no required executable verification {}",
                entry.id, entry.verification
            ));
        }
    }
    if found.len() != expected.len() {
        let missing = expected
            .keys()
            .filter(|source_id| !found.contains(**source_id))
            .take(8)
            .copied()
            .collect::<Vec<_>>();
        return Err(format!(
            "{} discovered production transitions have no stable-id/TLA-action/executable-verification binding; first: {missing:?}",
            expected.len() - found.len()
        ));
    }
    Ok(())
}

pub(super) fn check(root: &Path, production: &[Binding]) -> Result<(), String> {
    let actions = parse_action_bindings(ACTION_BINDINGS)?;
    let entries = registry(root, production, &actions)?;
    validate(root, production, &entries, &actions, VERIFICATION_SET)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn binding(source_id: &str) -> Binding {
        Binding {
            source_id: source_id.to_owned(),
            census_key: "sample".to_owned(),
            model: "Sample".to_owned(),
            verification: "sample::replays_tlc_edges".to_owned(),
        }
    }

    fn root() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temporary root");
        let spec = root.path().join("specs/tla/Sample.tla");
        fs::create_dir_all(spec.parent().expect("model directory")).expect("directory");
        fs::write(
            spec,
            r#"---- MODULE Sample ----
Init == TRUE
Step == TRUE
Progress == /\ Step
    \/ TRUE
Dormant == TRUE
Ghost == TRUE
Decoy == "Ghost" \* Step
Next == Progress
Spec == Init /\ [][Next]_vars
====
"#,
        )
        .expect("specification");
        root
    }

    #[test]
    fn bound_action_must_be_reachable_from_next() {
        let root = root();
        require_next_action(root.path(), "Sample", "Step").expect("transitively bound action");
        let error = require_next_action(root.path(), "Sample", "Dormant")
            .expect_err("declared but unreachable operator");
        assert!(error.contains("not reachable from Next"), "{error}");
        let ghost = require_next_action(root.path(), "Sample", "Ghost")
            .expect_err("string and comment references are not action edges");
        assert!(ghost.contains("not reachable from Next"), "{ghost}");
    }

    #[test]
    fn stable_ids_are_deterministic_and_source_specific() {
        let first = stable_id("crates/vb_runtime/src/sample.rs::first");
        let second = stable_id("crates/vb_runtime/src/sample.rs::second");
        assert_eq!(first, stable_id("crates/vb_runtime/src/sample.rs::first"));
        assert_ne!(first, second);
    }

    #[test]
    fn removing_a_production_transition_binding_fails_closed() {
        let root = root();
        let production = vec![
            binding("crates/vb_runtime/src/sample.rs::first"),
            binding("crates/vb_runtime/src/sample.rs::second"),
        ];
        let actions = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
        let complete = registry(root.path(), &production, &actions).expect("registry");
        validate(
            root.path(),
            &production,
            &complete,
            &actions,
            "sample::replays_tlc_edges\n",
        )
        .expect("complete binding");
        let removed = &complete[..1];
        let error = validate(
            root.path(),
            &production,
            removed,
            &actions,
            "sample::replays_tlc_edges\n",
        )
        .expect_err("removed binding must fail");
        assert!(
            error.contains("no stable-id/TLA-action/executable-verification binding"),
            "{error}"
        );
    }

    #[test]
    fn every_census_model_has_one_and_only_one_action_binding() {
        let root = root();
        let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
        let complete = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
        let extra = BTreeMap::from([
            ("Sample".to_owned(), "Progress".to_owned()),
            ("Stale".to_owned(), "Progress".to_owned()),
        ]);
        let entries = registry(root.path(), &production, &complete).expect("registry");
        validate(
            root.path(),
            &production,
            &entries,
            &extra,
            "sample::replays_tlc_edges\n",
        )
        .expect_err("stale model bindings must fail");
        let missing = BTreeMap::new();
        assert!(
            registry(root.path(), &production, &missing)
                .expect_err("missing model action binding must fail")
                .contains("no TLA action binding")
        );
    }

    #[test]
    fn census_row_binding_is_part_of_the_transition_identity() {
        let root = root();
        let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
        let actions = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
        let mut entries = registry(root.path(), &production, &actions).expect("registry");
        entries[0].census_key = "other".to_owned();
        assert!(
            validate(
                root.path(),
                &production,
                &entries,
                &actions,
                "sample::replays_tlc_edges\n",
            )
            .expect_err("wrong census row must fail")
            .contains("source belongs to sample")
        );
    }

    #[test]
    fn action_and_executable_verification_must_exist() {
        let root = root();
        let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
        let actions = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
        let mut entries = registry(root.path(), &production, &actions).expect("registry");
        entries[0].action = "Missing".to_owned();
        assert!(
            validate(
                root.path(),
                &production,
                &entries,
                &actions,
                "sample::replays_tlc_edges\n",
            )
            .expect_err("missing action")
            .contains("missing TLA+ action")
        );
        entries = registry(root.path(), &production, &actions).expect("registry");
        assert!(
            validate(
                root.path(),
                &production,
                &entries,
                &actions,
                "other::test\n",
            )
            .expect_err("missing executable verification")
            .contains("no required executable verification")
        );
    }
}
