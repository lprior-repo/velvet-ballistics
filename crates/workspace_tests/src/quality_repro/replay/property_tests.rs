use super::*;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

#[test]
fn only_the_requested_panic_can_supply_the_signature_and_case() -> Result<(), String> {
    let log = "test a ... FAILED\nthread 'a' (42) panicked at file:1:2:\nTest failed: expected\nminimal failing input: x = [\n    1,\n]\n\tsuccesses: 0\n";
    try_assert_eq!(
        counterexample(log, "a", "expected")?.as_deref(),
        Some("x = [\n    1,\n]")
    )?;
    try_assert_eq!(counterexample(log, "a", "x =")?, None)?;
    try_assert_eq!(
        counterexample(&log.replace("thread 'a'", "thread 'b'"), "a", "expected")?,
        None
    )?;
    try_assert_eq!(
        counterexample(&log.replace("test a ...", "test b ..."), "a", "expected")?,
        None
    )?;
    ensure!(
        counterexample(
            &log.replace("x = [", &"x".repeat(MAX_CASE + 1)),
            "a",
            "expected"
        )
        .is_err()
    )?;
    ensure!(counterexample(&log.replace("\tsuccesses:", "truncated"), "a", "expected").is_err())?;
    Ok(())
}

#[test]
fn repro_filename_preserves_selector_identity_after_truncation() {
    let mut prop = Property {
        package: "a".repeat(255),
        target: "fixture".into(),
        test: "a::b".into(),
        seed: u64::MAX,
        case: None,
    };
    let module = prop.name("test");
    assert!(valid_name(&format!("{module}.yaml")));
    prop.test = "a__b".into();
    assert_ne!(module, prop.name("test"));
    assert_ne!(prop.name("test"), prop.name("lib"));
}

#[test]
fn legacy_sources_reject_each_new_field() -> Result<(), String> {
    for mut doc in [
        json!({"kind":"failure-record","source":"workflow-replay","schema_version":1,"signature":"x","run_id":"1","events":["00"]}),
        json!({"kind":"failure-record","source":"fuzz","schema_version":1,"signature":"x","target":"f","artifact":"fuzz/artifacts/f/x"}),
    ] {
        let parse = |doc| serde_json::from_value::<Document>(doc).map_err(|e| e.to_string());
        parse(doc.clone())?.subject()?;
        for (key, value) in [
            ("package", json!("p")),
            ("case", json!("x")),
            ("test", json!("t")),
            ("seed", json!(0)),
        ] {
            doc.as_object_mut()
                .ok_or("document")?
                .insert(key.into(), value);
            ensure!(parse(doc.clone())?.subject().is_err(), "accepted {key}")?;
            doc.as_object_mut().ok_or("document")?.remove(key);
        }
    }
    Ok(())
}
