#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::try_assert_eq;

use std::path::{Path, PathBuf};

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| String::from("workspace root must be two parents above workspace_tests"))
}

#[test]
fn state8_kani_exact_grant_setup_detects_module_before_state11_execution() -> Result<(), String> {
    let root = workspace_root()?;
    let library = std::fs::read_to_string(root.join("crates/vb_core/src/lib.rs"))
        .map_err(|error| error.to_string())?;
    let harness = std::fs::read_to_string(
        root.join("crates/vb_core/src/verification/kani/kani_capability_harnesses.rs"),
    )
    .map_err(|error| error.to_string())?;

    let setup_status = if library
        .contains("#[path = \"verification/kani/kani_capability_harnesses.rs\"]")
        && library.contains("pub mod kani_capability_harnesses;")
        && harness.contains("#[kani::proof]")
        && harness.contains("fn capability_name_grants_harness()")
    {
        "KANI_SETUP_PRESENT"
    } else {
        "KANI_SETUP_MISSING"
    };

    try_assert_eq!(setup_status, "KANI_SETUP_PRESENT")?;
    Ok(())
}

#[test]
fn state8_fuzz_schema_setup_registers_required_capability_bins() -> Result<(), String> {
    let root = workspace_root()?;
    let manifest_path = root.join("fuzz/Cargo.toml");
    let manifest = std::fs::read_to_string(&manifest_path)
        .map_err(|error| format!("failed to read {}: {error}", manifest_path.display()))?;

    let name_bin = manifest.contains("name = \"capability_name_schema\"");
    let contract_bin = manifest.contains("name = \"capability_contract_schema\"");
    let setup_status = match (name_bin, contract_bin) {
        (true, true) => "FUZZ_BINS_PRESENT",
        _ => "FUZZ_BINS_MISSING",
    };

    try_assert_eq!(setup_status, "FUZZ_BINS_PRESENT")?;
    Ok(())
}
