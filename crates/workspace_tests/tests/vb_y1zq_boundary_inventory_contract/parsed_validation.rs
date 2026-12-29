use super::support::*;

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
fn parsed_metadata_survives_validation_at_each_local_root() {
    for path in [
        "crates/frame.rs",
        "scripts/check.sh",
        "fuzz/input.rs",
        "Cargo.toml",
    ] {
        let validated = validate_source(path).expect("valid local source");
        let [record] = validated.records.as_slice() else {
            panic!("expected one boundary")
        };
        assert_eq!(record.owner, FieldState::Present(Owner("transport".into())));
        assert_eq!(
            record.threat,
            FieldState::Present(ThreatStatement("untrusted frame".into()))
        );
        assert_eq!(
            record.review_status,
            FieldState::Present(ReviewStatus::Approved)
        );
        assert_eq!(record.source_path, PathBuf::from(path));
    }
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
