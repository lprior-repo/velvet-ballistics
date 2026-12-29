use super::*;
use velvet_ballistics_workspace_tests::try_assert_eq;

#[test]
fn scan_file_returns_input_read_failed_when_selected_input_is_undecodable() {
    let config = minimum_valid_scan_config();
    let input = binary_scan_input("fixtures/invalid-utf8.bin", vec![0xff, 0xfe, 0xfd]);

    let result = scan_file(input, &config);

    assert_eq!(
        result,
        Err(NamingScanError::InputReadFailed {
            path: repo_path("fixtures/invalid-utf8.bin"),
            source: "input is not supported UTF-8 text".to_string(),
        })
    );
}

#[test]
fn scan_file_finds_legacy_spelling_outside_allowlist_in_discovered_file()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    write_fixture_file(
        temp.path(),
        "docs/naming.md",
        "ok\nok\nlegacy Velvet-Ballastics\n",
    )?;
    let root = RepoRoot::new(temp.path().to_path_buf());
    let config = minimum_valid_scan_config();

    let inputs = discover_scan_inputs(root, &config).map_err(|e| format!("{e:?}"))?;
    let [input] = inputs.as_slice() else {
        return Err("expected exactly one file".into());
    };
    try_assert_eq!(
        scan_file(input.clone(), &config),
        Ok(vec![finding("docs/naming.md", 3, 8, CANONICAL_HYPHEN)])
    )?;
    Ok(())
}
