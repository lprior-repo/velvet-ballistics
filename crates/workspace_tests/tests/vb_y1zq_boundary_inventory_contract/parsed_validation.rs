use super::support::*;
use proptest::test_runner::{TestCaseError, TestCaseResult};

fn validate_source(source: &str) -> Result<ValidatedBoundaryInventory, BoundaryInventoryError> {
    let json = format!(
        r#"{{"schema_version":1,"boundaries":[{{"id":"frame","class":"ipc",
        "source_path":"{source}","owner":"transport","threat":"untrusted frame",
        "review_status":"approved","evidence":"vb-y1zq"}}]}}"#
    );
    validate_inventory(
        parse_inventory(json.as_bytes())?,
        workspace("complete_workspace"),
    )
}

#[test]
fn parsed_metadata_survives_validation_at_each_local_root() -> TestCaseResult {
    for path in [
        "crates/frame.rs",
        "scripts/check.sh",
        "fuzz/input.rs",
        "Cargo.toml",
    ] {
        let validated = validate_source(path).map_err(|error| {
            TestCaseError::fail(format!(
                "{path}: expected valid local source, got {error:?}"
            ))
        })?;
        let [record] = validated.records.as_slice() else {
            return Err(TestCaseError::fail(format!(
                "{path}: expected one boundary, got {}",
                validated.records.len()
            )));
        };
        proptest::prop_assert_eq!(
            &record.owner,
            &FieldState::Present(Owner("transport".into()))
        );
        proptest::prop_assert_eq!(
            &record.threat,
            &FieldState::Present(ThreatStatement("untrusted frame".into()))
        );
        proptest::prop_assert_eq!(
            &record.review_status,
            &FieldState::Present(ReviewStatus::Approved)
        );
        proptest::prop_assert_eq!(&record.source_path, &PathBuf::from(path));
    }
    Ok(())
}

#[test]
fn parsed_source_requires_local_components_and_exact_manifest() {
    for path in [
        "crates/../..",
        "scripts/a/../b",
        "fuzz/..",
        "/crates/frame.rs",
        "crates-other/frame.rs",
        "Cargo.toml/frame.rs",
        "Cargo.toml/",
        "Cargo.toml/.",
    ] {
        assert_eq!(
            validate_source(path),
            Err(BoundaryInventoryError::WorkspaceNotDiscoverable),
            "{path}"
        );
    }
}

// A reviewer is not an owner or a review decision. The first approved source
// must not mask missing or invalid metadata on another file of the same name.
fn review_pair(owner: &str, status: &str) -> Result<BoundaryInventory, BoundaryInventoryError> {
    let json = format!(
        r#"{{"schema_version":1,"boundaries":[
        {{"id":"wire","class":"ipc","source_path":"crates/frame.rs",
          "owner":"transport","reviewer":"testing","threat":"wire frame",
          "review_status":"approved","evidence":"vb-y1zq"}},
        {{"id":"harness","class":"decoder","source_path":"fuzz/frame.rs",
          {owner}"reviewer":"transport","threat":"malformed input",
          "review_status":"{status}","evidence":"vb-y1zq"}}
    ]}}"#
    );
    parse_inventory(json.as_bytes())
}

const HARNESS_OWNER: &str = r#""owner":"testing","#;

#[test]
fn unknown_review_status_is_preserved_then_refused_on_the_second_source() -> TestCaseResult {
    let inventory = review_pair(HARNESS_OWNER, "reviewed")
        .map_err(|error| TestCaseError::fail(format!("parse: {error:?}")))?;
    let [wire, harness] = inventory.records.as_slice() else {
        return Err(TestCaseError::fail("expected both sources"));
    };
    proptest::prop_assert_eq!(
        &wire.review_status,
        &FieldState::Present(ReviewStatus::Approved)
    );
    proptest::prop_assert_eq!(&harness.source_path, &PathBuf::from("fuzz/frame.rs"));
    proptest::prop_assert_eq!(
        &harness.review_status,
        &FieldState::Present(ReviewStatus::Other("reviewed".into()))
    );
    proptest::prop_assert_eq!(
        validate_inventory(inventory, workspace("complete_workspace")),
        Err(BoundaryInventoryError::ReviewStatusInvalid)
    );
    Ok(())
}

#[test]
fn reviewer_cannot_replace_the_owner_or_change_source_attribution() -> TestCaseResult {
    let validate = |owner| {
        review_pair(owner, "approved")
            .and_then(|inventory| validate_inventory(inventory, workspace("complete_workspace")))
    };
    proptest::prop_assert_eq!(validate(""), Err(BoundaryInventoryError::MissingOwner));
    let validated = validate(HARNESS_OWNER)
        .map_err(|error| TestCaseError::fail(format!("valid pair: {error:?}")))?;
    let [wire, harness] = validated.records.as_slice() else {
        return Err(TestCaseError::fail("expected both validated sources"));
    };
    for (record, id, path, owner) in [
        (wire, "wire", "crates/frame.rs", "transport"),
        (harness, "harness", "fuzz/frame.rs", "testing"),
    ] {
        proptest::prop_assert_eq!(record.id.as_str(), id);
        proptest::prop_assert_eq!(&record.source_path, &PathBuf::from(path));
        proptest::prop_assert_eq!(&record.owner, &FieldState::Present(Owner(owner.into())));
        proptest::prop_assert_eq!(
            &record.review_status,
            &FieldState::Present(ReviewStatus::Approved)
        );
    }
    Ok(())
}
