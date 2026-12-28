//! `serde_json` as a dependency of `vb_core` in every form a manifest can write it.
use super::shipped_packages::{sets_kani, shipped, with_tests_and_proofs};
use std::fs;
use std::path::Path;

const ROOT: &str = "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n[workspace.dependencies]\nfmt = { path = \"crates/serde_json\", package = \"serde_json\" }\nserde_json = { path = \"crates/serde_json\" }\nserde = { path = \"crates/serde\" }\n";
const LIBRARIES: &[&str] = &["serde_json", "serde", "helper"];

/// The manifest of `vb_core` after its `[package]`, and whether a build holds `serde_json`.
const CASES: &[(&str, bool)] = &[
    (
        "[dependencies]\nserde_json = { path = \"../serde_json\" }",
        true,
    ),
    ("[dependencies]\nserde_json.workspace = true", true),
    (
        "[dependencies]\n\"serde_json\" = { workspace = true }",
        true,
    ),
    ("[dependencies]\nfmt.workspace = true", true),
    ("[dependencies]\nfmt = { workspace = true }", true),
    (
        "[dependencies]\nx = { path = \"../serde_json/\", package = \"serde_json\" }",
        true,
    ),
    (
        "[dependencies]\nx.package = \"serde_json\"\nx.path = \"../serde_json\"",
        true,
    ),
    ("[dependencies.serde_json]\nworkspace = true", true),
    (
        "[dependencies.x]\npackage = \"serde_json\"\npath = \"../serde_json\"",
        true,
    ),
    (
        "[target.'cfg(unix)'.dependencies]\nserde_json.workspace = true",
        true,
    ),
    (
        "[target.'cfg(windows)'.dependencies]\nserde_json.workspace = true",
        true,
    ),
    (
        "[target.'cfg(any(unix, target_os = \"x.y\"))'.dependencies.serde_json]\nworkspace = true",
        true,
    ),
    (
        "[build-dependencies]\nserde_json.workspace = true # used by build.rs",
        true,
    ),
    (
        "[target.'cfg(not(kani))'.dependencies]\nserde_json.workspace = true",
        true,
    ),
    (
        "[target.'cfg(any(kani, unix))'.dependencies]\nserde_json.workspace = true",
        true,
    ),
    (
        "[target.'cfg(kani)'.dependencies]\nserde.workspace = true\n[dependencies]\nserde_json.workspace = true",
        true,
    ),
    ("[ dependencies ]\nserde_json.workspace = true", true),
    (
        "[\"target\".'cfg(unix)'.dependencies]\nserde_json.workspace = true",
        true,
    ),
    (
        "[target]\n\"cfg(unix)\".dependencies.serde_json.workspace = true",
        true,
    ),
    (
        "[target.'cfg(unix)']\ndependencies.serde_json.workspace = true",
        true,
    ),
    (
        "[target.'cfg(unix)']\ndependencies = { serde_json = { workspace = true } }",
        true,
    ),
    (
        "[dependencies]\n\"serde\\u005fjson\" = { workspace = true }",
        true,
    ),
    (
        "[dependencies]\nserde_json = { workspace = true, optional = true }",
        true,
    ),
    ("[dependencies]\nhelper = { path = \"../helper\" }", true),
    (
        "[target.'cfg(kani)'.dependencies]\nserde_json.workspace = true",
        false,
    ),
    (
        "[target.'cfg( kani )'.dependencies]\nserde_json.workspace = true",
        false,
    ),
    ("[dev-dependencies]\nserde_json.workspace = true", false),
    ("[features]\nserde_json = []", false),
    (
        "[dependencies]\n# serde_json.workspace = true\nserde = { workspace = true, features = [\n  \"derive\",\n] }",
        false,
    ),
];

const CONFIGS: &[(&str, bool)] = &[
    ("[build]\nrustflags = [\"--cfg\", \"kani\"]", true),
    (
        "[target.x86_64-unknown-linux-gnu]\nrustflags = [\n  \"--cfg=kani\",\n]",
        true,
    ),
    ("[env]\nRUSTFLAGS = '--cfg kani'", true),
    (
        "# rustflags = [\"--cfg\", \"kani\"]\n[alias]\nkani = \"run --bin kani\"",
        false,
    ),
];

pub(crate) fn self_test(root: &Path) -> bool {
    let directory = root.join(format!(
        "target/gate-tools/shipped-packages-{}",
        std::process::id()
    ));
    let packages = CASES.iter().fold(true, |all, (manifest, expected)| {
        let ships = written(&directory, manifest)
            .and_then(|()| shipped(&directory, "vb_core"))
            .map(|names| names.contains("serde_json"));
        report(manifest, ships, *expected) && all
    });
    let proofs = ["dev-dependencies", "target.'cfg(kani)'.dependencies"];
    let everything = proofs.iter().fold(true, |all, table| {
        let manifest = format!("[{table}]\nserde_json.workspace = true");
        let named = written(&directory, &manifest)
            .and_then(|()| with_tests_and_proofs(&directory, "vb_core"))
            .map(|names| names.contains("serde_json"));
        report(&manifest, named, true) && all
    });
    let broken = written(&directory, "[dependencies]\nserde_json = 1")
        .and_then(|()| shipped(&directory, "vb_core"));
    let refused = broken.is_err() && shipped(&directory, "vb_none").is_err();
    let configs = CONFIGS.iter().fold(true, |all, (config, expected)| {
        report(config, Ok(sets_kani(config)), *expected) && all
    });
    let removed = fs::remove_dir_all(&directory).is_ok();
    packages && everything && refused && configs && removed
}

fn report(text: &str, actual: Result<bool, String>, expected: bool) -> bool {
    let passed = actual == Ok(expected);
    if !passed {
        eprintln!("SelfTest: FAIL expected={expected} actual={actual:?} for {text:?}");
    }
    passed
}

fn written(directory: &Path, manifest: &str) -> Result<(), String> {
    // The lock file of the case before names other packages.
    if directory.join("Cargo.lock").is_file() {
        fs::remove_file(directory.join("Cargo.lock")).map_err(|error| error.to_string())?;
    }
    write(directory, "Cargo.toml", ROOT)?;
    for name in LIBRARIES {
        let uses = if *name == "helper" {
            "[dependencies]\nserde_json.workspace = true\n"
        } else {
            "[features]\nderive = []\n"
        };
        member(directory, name, uses)?;
    }
    member(directory, "vb_core", manifest)
}

fn member(directory: &Path, name: &str, rest: &str) -> Result<(), String> {
    let package =
        format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2024\"\n{rest}\n");
    write(directory, &format!("crates/{name}/Cargo.toml"), &package)?;
    write(directory, &format!("crates/{name}/src/lib.rs"), "")
}

fn write(directory: &Path, name: &str, text: &str) -> Result<(), String> {
    let path = directory.join(name);
    let parent = path.parent().map_or(directory, |parent| parent);
    fs::create_dir_all(parent)
        .and_then(|()| fs::write(&path, text))
        .map_err(|error| format!("{}: {error}", path.display()))
}
