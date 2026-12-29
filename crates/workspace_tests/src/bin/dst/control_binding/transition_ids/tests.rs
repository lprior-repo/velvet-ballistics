use super::*;
use std::fs;

#[test]
fn replay_sources_bind_their_own_next_edge() -> Result<(), String> {
    let root = crate::runner::root();
    let cases = [
        (
            "RunImage",
            "Push",
            "vb_runtime/recovery/image.rs::head",
            "Load",
        ),
        (
            "RunImage",
            "Push",
            "vb_runtime/recovery/image.rs::take",
            "Load",
        ),
        (
            "DelayedRetry",
            "Tick",
            "vb_runtime/shard/fencing.rs::FencingTokens::reserve_failed",
            "Crash",
        ),
        (
            "CarrierLoan",
            "Loan",
            "vb_storage/continuation_carrier/budget.rs::ComponentAllowance < '_ >::drop",
            "Abandon",
        ),
    ];
    for (model, default, source, actual) in cases {
        let mut item = binding(source);
        item.model = model.into();
        let actions = BTreeMap::from([(model.to_owned(), default.to_owned())]);
        let production = [item];
        let mut entries = registry(root, &production, &actions)?;
        let entry = entries.first_mut().ok_or("no entry")?;
        if entry.action != actual || entry.id != stable_id(source) {
            return Err(format!(
                "{source} expected {model}.{actual}, got {}",
                entry.action
            ));
        }
        entry.action = default.into();
        let err = validate(
            root,
            &production,
            &entries,
            &actions,
            "sample::replays_tlc_edges\n",
        )
        .err()
        .ok_or("a reachable but incorrect action passed validation")?;
        require_reason(err, "missing TLA+ action")?;
    }
    Ok(())
}

fn binding(source_id: &str) -> Binding {
    Binding {
        source_id: source_id.to_owned(),
        census_key: "sample".to_owned(),
        model: "Sample".to_owned(),
        verification: "sample::replays_tlc_edges".to_owned(),
    }
}

fn root() -> std::io::Result<tempfile::TempDir> {
    let root = tempfile::tempdir()?;
    let dir = root.path().join("specs/tla");
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("Sample.tla"),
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
    )?;
    Ok(root)
}

fn require_reason(error: String, expected: &str) -> Result<(), String> {
    if !error.contains(expected) {
        return Err(format!("expected {expected:?}, got {error:?}"));
    }
    Ok(())
}

#[test]
fn bound_action_must_be_reachable_from_next() -> Result<(), Box<dyn std::error::Error>> {
    let root = root()?;
    require_next_action(root.path(), "Sample", "Step")?;
    let error = require_next_action(root.path(), "Sample", "Dormant")
        .err()
        .ok_or("declared but unreachable operator")?;
    require_reason(error, "not reachable from Next")?;
    let ghost = require_next_action(root.path(), "Sample", "Ghost")
        .err()
        .ok_or("string and comment references are not action edges")?;
    require_reason(ghost, "not reachable from Next")?;
    Ok(())
}

#[test]
fn stable_ids_are_deterministic_and_source_specific() {
    let first = stable_id("crates/vb_runtime/src/sample.rs::first");
    let second = stable_id("crates/vb_runtime/src/sample.rs::second");
    assert_eq!(first, stable_id("crates/vb_runtime/src/sample.rs::first"));
    assert_ne!(first, second);
}

#[test]
fn removing_a_production_transition_binding_fails_closed() -> Result<(), Box<dyn std::error::Error>>
{
    let root = root()?;
    let production = vec![
        binding("crates/vb_runtime/src/sample.rs::first"),
        binding("crates/vb_runtime/src/sample.rs::second"),
    ];
    let actions = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
    let complete = registry(root.path(), &production, &actions)?;
    validate(
        root.path(),
        &production,
        &complete,
        &actions,
        "sample::replays_tlc_edges\n",
    )?;
    let removed = complete.get(..1).ok_or("missing first binding")?;
    let error = validate(
        root.path(),
        &production,
        removed,
        &actions,
        "sample::replays_tlc_edges\n",
    )
    .err()
    .ok_or("removed binding must fail")?;
    require_reason(
        error,
        "no stable-id/TLA-action/executable-verification binding",
    )?;
    Ok(())
}

#[test]
fn every_census_model_has_one_and_only_one_action_binding() -> Result<(), Box<dyn std::error::Error>>
{
    let root = root()?;
    let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
    let complete = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
    let extra = BTreeMap::from([
        ("Sample".to_owned(), "Progress".to_owned()),
        ("Stale".to_owned(), "Progress".to_owned()),
    ]);
    let entries = registry(root.path(), &production, &complete)?;
    validate(
        root.path(),
        &production,
        &entries,
        &extra,
        "sample::replays_tlc_edges\n",
    )
    .err()
    .ok_or("stale model bindings must fail")?;
    let missing = BTreeMap::new();
    require_reason(
        registry(root.path(), &production, &missing)
            .err()
            .ok_or("missing model action binding must fail")?,
        "no TLA action binding",
    )?;
    Ok(())
}

#[test]
fn census_row_binding_is_part_of_the_transition_identity() -> Result<(), Box<dyn std::error::Error>>
{
    let root = root()?;
    let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
    let actions = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
    let mut entries = registry(root.path(), &production, &actions)?;
    entries.first_mut().ok_or("missing transition")?.census_key = "other".to_owned();
    require_reason(
        validate(
            root.path(),
            &production,
            &entries,
            &actions,
            "sample::replays_tlc_edges\n",
        )
        .err()
        .ok_or("wrong census row must fail")?,
        "source belongs to sample",
    )?;
    Ok(())
}

#[test]
fn action_and_executable_verification_must_exist() -> Result<(), Box<dyn std::error::Error>> {
    let root = root()?;
    let production = vec![binding("crates/vb_runtime/src/sample.rs::transition")];
    let actions = BTreeMap::from([("Sample".to_owned(), "Progress".to_owned())]);
    let mut entries = registry(root.path(), &production, &actions)?;
    entries.first_mut().ok_or("missing transition")?.action = "Missing".to_owned();
    require_reason(
        validate(
            root.path(),
            &production,
            &entries,
            &actions,
            "sample::replays_tlc_edges\n",
        )
        .err()
        .ok_or("missing action")?,
        "missing TLA+ action",
    )?;
    entries = registry(root.path(), &production, &actions)?;
    require_reason(
        validate(
            root.path(),
            &production,
            &entries,
            &actions,
            "other::test\n",
        )
        .err()
        .ok_or("missing executable verification")?,
        "no required executable verification",
    )?;
    Ok(())
}
