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

mod tla;

use tla::{parse_action_bindings, require_next_action};

// A model can contain both the normal operation and its recovery or abandonment.
// Keep one v1 ID per source, but do not attribute those paths to the normal edge.
fn source_action<'a>(binding: &Binding, default: &'a str) -> &'a str {
    match (binding.model.as_str(), binding.source_id.as_str()) {
        (
            "RunImage",
            "vb_runtime/recovery/image.rs::head" | "vb_runtime/recovery/image.rs::take",
        ) => "Load",
        ("DelayedRetry", "vb_runtime/shard/fencing.rs::FencingTokens::reserve_failed")
        | (
            "DelayedRetry",
            "vb_runtime/shard/lifecycle/retry_delay_recovery.rs::Shard::recovered_retry_timer"
            | "vb_runtime/shard/lifecycle/retry_delay_recovery.rs::Shard::publish_failed_ticket"
            | "vb_runtime/shard/lifecycle/retry_delay_recovery.rs::Shard::restore_retry_boundary_frame",
        ) => "Crash",
        (
            "CarrierLoan",
            "vb_storage/continuation_carrier/budget.rs::ComponentAllowance < '_ >::drop",
        ) => "Abandon",
        _ => default,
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
        let action = source_action(binding, action);
        entries.push(Entry {
            id: stable_id(&binding.source_id),
            source_id: binding.source_id.clone(),
            census_key: binding.census_key.clone(),
            model: binding.model.clone(),
            action: action.to_owned(),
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
        if actions
            .get(&entry.model)
            .map(|default| source_action(binding, default))
            != Some(entry.action.as_str())
        {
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
            expected.len().saturating_sub(found.len())
        ));
    }
    Ok(())
}

/// `unmeasured` names models that a census row claims and nobody measured yet.
/// Their actions must exist, but no transition is bound to them.
pub(super) fn check(
    root: &Path,
    production: &[Binding],
    unmeasured: &BTreeSet<String>,
) -> Result<(), String> {
    let mut actions = parse_action_bindings(ACTION_BINDINGS)?;
    let measured: BTreeSet<&str> = production.iter().map(|b| b.model.as_str()).collect();
    for model in unmeasured {
        if measured.contains(model.as_str()) {
            continue;
        }
        let action = actions
            .remove(model)
            .ok_or_else(|| format!("unmeasured model {model} has no TLA action binding"))?;
        require_next_action(root, model, &action)?;
    }
    let entries = registry(root, production, &actions)?;
    validate(root, production, &entries, &actions, VERIFICATION_SET)
}

#[cfg(test)]
mod tests;
