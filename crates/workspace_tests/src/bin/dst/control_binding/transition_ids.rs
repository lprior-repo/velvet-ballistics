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

fn stable_id(source_id: &str, action: &str) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(b"velvet-ballistics/dst-transition-action/v2\0");
    hash.update(source_id.as_bytes());
    hash.update(&[0]);
    hash.update(action.as_bytes());
    format!("VB-DST-{}", hash.finalize().to_hex())
}

fn parse_action_bindings(text: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut actions = BTreeMap::<String, BTreeSet<String>>::new();
    for (line_number, line) in text.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.len() != 2 || fields.iter().any(|field| field.is_empty()) {
            return Err(format!(
                "invalid TLA action binding at line {}",
                line_number + 1
            ));
        }
        let [model, action] = [fields[0], fields[1]];
        if !action
            .chars()
            .enumerate()
            .all(|(index, character)| {
                if index == 0 {
                    character.is_ascii_uppercase()
                } else {
                    character.is_ascii_alphanumeric() || character == '_'
                }
            })
        {
            return Err(format!("invalid TLA action name {action:?}"));
        }
        if !actions
            .entry(model.to_owned())
            .or_default()
            .insert(action.to_owned())
        {
            return Err(format!("duplicate TLA action binding for {model}.{action}"));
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

fn code_before_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut chars = line.char_indices().peekable();
    while let Some((index, character)) = chars.next() {
        if character == '"' {
            if quoted && chars.peek().is_some_and(|(_, next)| *next == '"') {
                chars.next();
                continue;
            }
            quoted = !quoted;
        }
        if !quoted
            && character == '\\'
            && chars.peek().is_some_and(|(_, next)| *next == '*')
        {
            return &line[..index];
        }
    }
    line
}

fn definitions(source: &str) -> BTreeMap<String, String> {
    let mut definitions = BTreeMap::<String, String>::new();
    let mut current: Option<String> = None;
    for line in source.lines() {
        let line = code_before_comment(line);
        if line.trim() == "====" {
            break;
        }
        if line.trim_start() != line {
            if let Some(name) = &current {
                definitions
                    .entry(name.clone())
                    .and_modify(|body| {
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
            definitions
                .entry(name.clone())
                .and_modify(|body| {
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
        if character == '\\'
            && chars.peek().is_some_and(|(_, next)| *next == '*')
        {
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

fn has_primed_assignment(expression: &str) -> bool {
    let mut chars = expression.char_indices().peekable();
    let mut quoted = false;
    while let Some((_, character)) = chars.next() {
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
        if character == '\'' {
            return true;
        }
    }
    false
}

fn next_actions(source: &str) -> BTreeSet<String> {
    fn reaches(
        definitions: &BTreeMap<String, String>,
        current: &str,
        active: &mut BTreeSet<String>,
        memo: &mut BTreeMap<String, BTreeSet<String>>,
    ) -> BTreeSet<String> {
        if let Some(actions) = memo.get(current) {
            return actions.clone();
        }
        if !active.insert(current.to_owned()) {
            return BTreeSet::new();
        }
        let Some(body) = definitions.get(current) else {
            active.remove(current);
            return BTreeSet::new();
        };
        if current != "Next" && has_primed_assignment(body) {
            let found = BTreeSet::from([current.to_owned()]);
            active.remove(current);
            memo.insert(current.to_owned(), found.clone());
            return found;
        }
        let mut found = BTreeSet::new();
        for name in identifiers(body) {
            if definitions.contains_key(&name) {
                found.extend(reaches(definitions, &name, active, memo));
            }
        }
        if current != "Next" && found.is_empty() && identifiers(body).contains("UNCHANGED") {
            found.insert(current.to_owned());
        }
        active.remove(current);
        memo.insert(current.to_owned(), found.clone());
        found
    }

    let definitions = definitions(source);
    if definitions.contains_key("Next") {
        reaches(
            &definitions,
            "Next",
            &mut BTreeSet::new(),
            &mut BTreeMap::new(),
        )
    } else {
        BTreeSet::new()
    }
}

fn action_in_next(source: &str, action: &str) -> bool {
    next_actions(source).contains(action)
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
            "TLA action binding {model}.{action} is not a Next-reachable transition in {path}"
        ))
    }
}

fn require_complete_actions(
    root: &Path,
    model: &str,
    configured: &BTreeSet<String>,
) -> Result<(), String> {
    let (path, source) = action_source(root, model)?;
    let discovered = next_actions(&source);
    if discovered != *configured {
        return Err(format!(
            "TLA transition bindings for {model} do not match Next-reachable actions in {path}; missing: {:?}; extra: {:?}",
            discovered.difference(configured).collect::<Vec<_>>(),
            configured.difference(&discovered).collect::<Vec<_>>()
        ));
    }
    Ok(())
}

fn registry(
    root: &Path,
    production: &[Binding],
    actions: &BTreeMap<String, BTreeSet<String>>,
) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    let mut checked_models = BTreeSet::new();
    for binding in production {
        let model_actions = actions.get(&binding.model).ok_or_else(|| {
            format!(
                "production transition {} has no TLA action bindings for model {}",
                binding.source_id, binding.model
            )
        })?;
        if checked_models.insert(binding.model.as_str()) {
            require_complete_actions(root, &binding.model, model_actions)?;
        }
        for action in model_actions {
            entries.push(Entry {
                id: stable_id(&binding.source_id, action),
                source_id: binding.source_id.clone(),
                census_key: binding.census_key.clone(),
                model: binding.model.clone(),
                action: action.clone(),
                verification: binding.verification.clone(),
            });
        }
    }
    Ok(entries)
}


fn validate(
    root: &Path,
    production: &[Binding],
    entries: &[Entry],
    actions: &BTreeMap<String, BTreeSet<String>>,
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
            expected_models.difference(&configured_models).copied().collect::<Vec<_>>(),
            configured_models.difference(&expected_models).copied().collect::<Vec<_>>()
        ));
    }
    for binding in production {
        if expected.insert(binding.source_id.as_str(), binding).is_some() {
            return Err(format!(
                "production transition {} has more than one census binding",
                binding.source_id
            ));
        }
    }
    for model in &expected_models {
        let model_actions = actions.get(*model).ok_or_else(|| {
            format!("census model {model} has no TLA action bindings")
        })?;
        require_complete_actions(root, model, model_actions)?;
    }
    let model_verifications: BTreeMap<_, _> = production
        .iter()
        .map(|binding| (binding.model.as_str(), binding.verification.as_str()))
        .collect();
    if model_verifications.len() != expected_models.len() {
        return Err("census assigns inconsistent executable verifications to a TLA model".to_owned());
    }
    let mut found_sources = BTreeSet::new();
    let mut found_pairs = BTreeSet::new();
    let mut stable_ids = BTreeSet::new();
    for entry in entries {
        let Some(binding) = expected.get(entry.source_id.as_str()) else {
            return Err(format!(
                "transition registry contains undiscovered production function {}",
                entry.source_id
            ));
        };
        found_sources.insert(entry.source_id.as_str());
        if !found_pairs.insert((entry.source_id.as_str(), entry.action.as_str())) {
            return Err(format!(
                "production transition {} has duplicate action bindings for {}",
                entry.source_id, entry.action
            ));
        }
        if !stable_ids.insert(entry.id.as_str()) {
            return Err(format!("stable transition id {} is duplicated", entry.id));
        }
        if entry.id != stable_id(&entry.source_id, &entry.action) {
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
        if !actions
            .get(&entry.model)
            .is_some_and(|model_actions| model_actions.contains(&entry.action))
        {
            return Err(format!(
                "transition {} binds missing TLA+ action {}.{}",
                entry.id, entry.model, entry.action
            ));
        }
        if entry.verification != binding.verification
            || model_verifications.get(entry.model.as_str()) != Some(&entry.verification.as_str())
            || !required.lines().any(|name| name == entry.verification)
        {
            return Err(format!(
                "transition {} has no required executable verification {}",
                entry.id, entry.verification
            ));
        }
    }
    let expected_sources: BTreeSet<_> = expected.keys().copied().collect();
    if found_sources != expected_sources {
        let missing = expected_sources
            .difference(&found_sources)
            .take(8)
            .copied()
            .collect::<Vec<_>>();
        return Err(format!(
            "{} discovered production transitions have no action binding; first: {missing:?}",
            expected_sources.len() - found_sources.len()
        ));
    }
    let expected_entries: BTreeSet<_> = production
        .iter()
        .flat_map(|binding| {
            actions
                .get(&binding.model)
                .into_iter()
                .flat_map(move |model_actions| {
                    model_actions
                        .iter()
                        .map(move |action| (binding.source_id.as_str(), action.as_str()))
                })
        })
        .collect();
    let actual_entries: BTreeSet<_> = entries
        .iter()
        .map(|entry| (entry.source_id.as_str(), entry.action.as_str()))
        .collect();
    if actual_entries != expected_entries {
        let missing = expected_entries
            .difference(&actual_entries)
            .take(8)
            .copied()
            .collect::<Vec<_>>();
        let extra = actual_entries
            .difference(&expected_entries)
            .take(8)
            .copied()
            .collect::<Vec<_>>();
        return Err(format!(
            "transition registry does not cover every required source/action pair; missing: {missing:?}; extra: {extra:?}"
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

    fn actions(names: &[&str]) -> BTreeMap<String, BTreeSet<String>> {
        BTreeMap::from([(
            "Sample".to_owned(),
            names.iter().map(|name| (*name).to_owned()).collect(),
        )])
    }

    fn root() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temporary root");
        let spec = root.path().join("specs/tla/Sample.tla");
        fs::create_dir_all(spec.parent().expect("model directory")).expect("directory");
        fs::write(
            spec,
            r#"---- MODULE Sample ----
Init == TRUE
Accept == /\ x' = 1
Refuse == /\ UNCHANGED x
Progress == Accept \/ Refuse
Dormant == TRUE
Ghost == TRUE
Decoy == "Ghost" \* Accept
Next == Progress
Spec == Init /\ [][Next]_vars
====
"#,
        )
        .expect("specification");
        root
    }

    #[test]
    fn next_reachability_finds_named_action_and_refusal_leaves_not_aliases() {
        let root = root();
        let complete = BTreeSet::from(["Accept".to_owned(), "Refuse".to_owned()]);
        require_complete_actions(root.path(), "Sample", &complete).expect("all Next leaves");
        for alias in ["Progress", "Dormant", "Ghost", "Decoy"] {
            let error = require_next_action(root.path(), "Sample", alias)
                .expect_err("wrapper, unreachable operator, string and comment are not actions");
            assert!(error.contains("not a Next-reachable transition"), "{error}");
        }
        let removed_refusal = BTreeSet::from(["Accept".to_owned()]);
        let error = require_complete_actions(root.path(), "Sample", &removed_refusal)
            .expect_err("omitted refusal is checked against TLA Next");
        assert!(error.contains("Refuse"), "{error}");
    }

    #[test]
    fn parser_allows_multiple_actions_and_rejects_duplicate_pairs() {
        let parsed = parse_action_bindings("Sample\tAccept\nSample\tRefuse\n")
            .expect("distinct action rows");
        assert_eq!(
            parsed.get("Sample"),
            Some(&BTreeSet::from(["Accept".to_owned(), "Refuse".to_owned()]))
        );
        assert!(parse_action_bindings("Sample\tAccept\nSample\tAccept\n")
            .expect_err("duplicate action identity")
            .contains("duplicate TLA action binding for Sample.Accept"));
    }

    #[test]
    fn stable_ids_are_deterministic_and_action_specific() {
        let source = "crates/vb_runtime/src/sample.rs::first";
        let accept = stable_id(source, "Accept");
        let refuse = stable_id(source, "Refuse");
        assert_eq!(accept, stable_id(source, "Accept"));
        assert_ne!(accept, refuse);
    }

    #[test]
    fn every_source_action_pair_is_required() {
        let root = root();
        let production = vec![
            binding("crates/vb_runtime/src/sample.rs::first"),
            binding("crates/vb_runtime/src/sample.rs::second"),
        ];
        let configured = actions(&["Accept", "Refuse"]);
        let complete = registry(root.path(), &production, &configured).expect("complete registry");
        validate(
            root.path(),
            &production,
            &complete,
            &configured,
            "sample::replays_tlc_edges\n",
        )
        .expect("every source/action pair");
        let removed: Vec<_> = complete
            .iter()
            .filter(|entry| {
                entry.source_id != production[1].source_id || entry.action != "Refuse"
            })
            .cloned()
            .collect();
        let error = validate(
            root.path(),
            &production,
            &removed,
            &configured,
            "sample::replays_tlc_edges\n",
        )
        .expect_err("removing one source's refusal must fail");
        assert!(error.contains("missing"), "{error}");
    }

    #[test]
    fn missing_sources_and_stale_or_unbound_models_fail() {
        let root = root();
        let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
        let configured = actions(&["Accept", "Refuse"]);
        let complete = registry(root.path(), &production, &configured).expect("complete registry");
        let missing = validate(
            root.path(),
            &production,
            &[],
            &configured,
            "sample::replays_tlc_edges\n",
        )
        .expect_err("missing source entries");
        assert!(missing.contains("no action binding"), "{missing}");

        let extra = BTreeMap::from([
            ("Sample".to_owned(), BTreeSet::from(["Accept".to_owned(), "Refuse".to_owned()])),
            ("Stale".to_owned(), BTreeSet::from(["Step".to_owned()])),
        ]);
        assert!(validate(
            root.path(),
            &production,
            &complete,
            &extra,
            "sample::replays_tlc_edges\n",
        )
        .expect_err("stale model")
        .contains("unused"));
        assert!(registry(root.path(), &production, &BTreeMap::new())
            .expect_err("missing model")
            .contains("no TLA action bindings"));
    }

    #[test]
    fn census_row_and_required_executable_are_enforced() {
        let root = root();
        let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
        let configured = actions(&["Accept", "Refuse"]);
        let mut entries = registry(root.path(), &production, &configured).expect("registry");
        entries[0].census_key = "other".to_owned();
        assert!(validate(
            root.path(),
            &production,
            &entries,
            &configured,
            "sample::replays_tlc_edges\n",
        )
        .expect_err("wrong census row")
        .contains("source belongs to sample"));

        entries = registry(root.path(), &production, &configured).expect("registry");
        assert!(validate(root.path(), &production, &entries, &configured, "other::test\n")
            .expect_err("not a required executable")
            .contains("no required executable verification"));
    }

    #[test]
    fn missing_manifest_action_is_rejected_against_next_not_itself() {
        let root = root();
        let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
        let omitted_refusal = actions(&["Accept"]);
        let error = registry(root.path(), &production, &omitted_refusal)
            .expect_err("manifest omits the Next-reachable refusal");
        assert!(error.contains("Refuse"), "{error}");
    }
}
