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
