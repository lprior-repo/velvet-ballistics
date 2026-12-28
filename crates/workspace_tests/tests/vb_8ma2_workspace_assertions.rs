#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const EXTRA_MEMBER_MANIFESTS: &[(&str, &str)] = &[
    ("crates/kani_support", "kani_support"),
    ("crates/vb_http", "vb_http"),
    ("crates/vb_validate", "vb_validate"),
    ("crates/vb_compile", "vb_compile"),
    ("crates/vb_yaml", "vb_yaml"),
    ("crates/vb_expr", "vb_expr"),
    ("crates/velvet_ballistics", "velvet-ballistics"),
    (
        "crates/workspace_tests",
        "velvet-ballistics-workspace-tests",
    ),
    ("fuzz", "velvet-ballistics-fuzz"),
];

fn repo_root() -> Result<PathBuf, std::env::VarError> {
    std::env::var("CARGO_MANIFEST_DIR").map(|dir| Path::new(&dir).join("../.."))
}

fn copy_assertion_scripts(root: &Path) -> Result<(), std::io::Error> {
    let scripts = root.join("scripts");
    fs::create_dir_all(&scripts)?;
    let source_root = repo_root().map_err(std::io::Error::other)?;
    fs::copy(
        source_root.join("scripts/check-workspace-assertions.rs"),
        scripts.join("check-workspace-assertions.rs"),
    )?;
    fs::copy(
        source_root.join("scripts/check_workspace_assertions_driver.rs"),
        scripts.join("check_workspace_assertions_driver.rs"),
    )?;
    for name in ["shipped_packages.rs", "shipped_packages_cases.rs"] {
        fs::copy(source_root.join("scripts").join(name), scripts.join(name))?;
    }
    fs::copy(
        source_root.join("scripts/check-workspace-assertions.sh"),
        scripts.join("check-workspace-assertions.sh"),
    )?;
    Ok(())
}

fn write_file(path: &Path, contents: &str) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, contents)
}

/// A package that cargo can resolve: its manifest and the files its targets name.
fn write_package(root: &Path, member: &str, manifest: &str) -> Result<(), std::io::Error> {
    let directory = root.join(member);
    write_file(&directory.join("Cargo.toml"), manifest)?;
    write_file(&directory.join("src/lib.rs"), "")?;
    write_file(&directory.join("src/main.rs"), "fn main() {}\n")
}

fn write_manifest(root: &Path, extra_member: Option<&str>) -> Result<(), std::io::Error> {
    let extra = extra_member.map_or(String::new(), |member| format!("    \"{member}\",\n"));
    let content = format!(
        "[workspace]\nmembers = [\n\
         \"crates/kani_support\",\n\
         \"crates/vb_core\",\n\
         \"crates/vb_http\",\n\
         \"crates/vb_yaml\",\n\
         \"crates/vb_validate\",\n\
         \"crates/vb_expr\",\n\
         \"crates/vb_compile\",\n\
         \"crates/vb_storage\",\n\
         \"crates/vb_runtime\",\n\
         \"crates/vb_ipc\",\n\
         \"crates/velvet_ballistics\",\n\
         \"crates/workspace_tests\",\n\
         \"fuzz\",\n{extra}]\nexclude = [\"target/miri-tmp\"]\n"
    );
    write_file(&root.join("Cargo.toml"), &content)
}

fn write_boundary_crates(root: &Path, forbidden_dep: Option<&str>) -> Result<(), std::io::Error> {
    if let Some(name) = forbidden_dep {
        write_dependency(root, name, name)?;
    }
    let dependency = forbidden_dep.map(|name| format!("{name} = {{ path = \"../{name}\" }}\n"));
    write_boundary_crates_with_dependency(root, dependency.as_deref())?;
    write_extra_member_manifests(root)
}

fn write_dependency(root: &Path, directory: &str, package: &str) -> Result<(), std::io::Error> {
    let manifest = format!("[package]\nname = \"{package}\"\nedition = \"2024\"\n");
    write_package(root, &format!("crates/{directory}"), &manifest)
}

fn write_boundary_crates_with_dependency(
    root: &Path,
    dependency_line: Option<&str>,
) -> Result<(), std::io::Error> {
    for crate_name in ["vb_core", "vb_runtime", "vb_storage", "vb_ipc"] {
        let dependency = if crate_name == "vb_core" {
            dependency_line.unwrap_or_default().to_owned()
        } else {
            String::new()
        };
        write_package(
            root,
            &format!("crates/{crate_name}"),
            &format!(
                r#"[package]
name = "{crate_name}"
edition = "2024"

[dependencies]
{dependency}
[features]
default = []
bench = []
kani-diagnostic-codes = []
verus-kernels = []
volatile = []
test-util = []
"#
            ),
        )?;
    }
    Ok(())
}

fn write_extra_member_manifests(root: &Path) -> Result<(), std::io::Error> {
    for &(member, package_name) in EXTRA_MEMBER_MANIFESTS {
        let mut manifest =
            format!("[package]\nname = \"{package_name}\"\nedition = \"2024\"\n\n[dependencies]\n");
        if member == "crates/velvet_ballistics" {
            manifest.push_str("\n[lib]\nname = \"vb_cli\"\npath = \"src/lib.rs\"\n\n[[bin]]\nname = \"velvet-ballistics\"\npath = \"src/main.rs\"\n");
        }
        if member == "crates/vb_validate" {
            manifest.push_str("\n[features]\ndefault = []\nverus = []\n");
        }
        write_package(root, member, &manifest)?;
    }
    Ok(())
}

fn workspace_with(
    forbidden_dep: Option<&str>,
    extra_member: Option<&str>,
) -> Result<tempfile::TempDir, std::io::Error> {
    let dir = tempfile::tempdir()?;
    copy_assertion_scripts(dir.path())?;
    write_manifest(dir.path(), extra_member)?;
    write_boundary_crates(dir.path(), forbidden_dep)?;
    Ok(dir)
}

fn workspace_with_dependency_line(
    dependency_line: &str,
    (directory, package): (&str, &str),
) -> Result<tempfile::TempDir, std::io::Error> {
    let dir = tempfile::tempdir()?;
    copy_assertion_scripts(dir.path())?;
    write_manifest(dir.path(), None)?;
    write_dependency(dir.path(), directory, package)?;
    write_boundary_crates_with_dependency(dir.path(), Some(dependency_line))?;
    write_extra_member_manifests(dir.path())?;
    Ok(dir)
}

fn run_assertions(root: &Path) -> Result<Output, std::io::Error> {
    Command::new("bash")
        .arg("scripts/check-workspace-assertions.sh")
        .current_dir(root)
        .output()
}

fn stderr_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn valid_workspace_passes_sharpened_assertions() -> TestResult {
    let workspace = workspace_with(None, None)?;
    let output = run_assertions(workspace.path())?;
    ensure!(output.status.success(), "{}", stderr_text(&output))?;
    Ok(())
}

#[test]
fn forbidden_ui_dependency_fails_target_crate() -> TestResult {
    let workspace = workspace_with(Some("vb_ui_makepad"), None)?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(stderr.contains("crates/vb_core/Cargo.toml"), "{stderr}")?;
    ensure!(stderr.contains("forbidden UI dependency"), "{stderr}")?;
    ensure!(stderr.contains("vb_ui_makepad"), "{stderr}")?;
    Ok(())
}

#[test]
fn unexpected_workspace_member_fails_exact_gate() -> TestResult {
    let workspace = workspace_with(None, Some("crates/vb_surprise"))?;
    write_dependency(workspace.path(), "vb_surprise", "vb_surprise")?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(stderr.contains("workspace.members unexpected"), "{stderr}")?;
    ensure!(stderr.contains("crates/vb_surprise"), "{stderr}")?;
    Ok(())
}

#[test]
fn forbidden_runtime_format_dependency_fails_target_crate() -> TestResult {
    let workspace = workspace_with(Some("serde_json"), None)?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(
        stderr.contains("forbidden runtime format dependency"),
        "{stderr}"
    )?;
    ensure!(stderr.contains("serde_json"), "{stderr}")?;
    Ok(())
}

#[test]
fn renamed_forbidden_ui_dependency_fails_target_crate() -> TestResult {
    let workspace = workspace_with_dependency_line(
        "ui = { package = \"vb_ui_makepad\", path = \"../vb_ui_makepad\" }\n",
        ("vb_ui_makepad", "vb_ui_makepad"),
    )?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(stderr.contains("crates/vb_core/Cargo.toml"), "{stderr}")?;
    ensure!(stderr.contains("forbidden UI dependency"), "{stderr}")?;
    ensure!(stderr.contains("vb_ui_makepad"), "{stderr}")?;
    Ok(())
}

#[test]
fn renamed_forbidden_runtime_format_dependency_fails_target_crate() -> TestResult {
    let workspace = workspace_with_dependency_line(
        "fmt = { package = \"serde_json\", path = \"../serde_json\" }\n",
        ("serde_json", "serde_json"),
    )?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(
        stderr.contains("forbidden runtime format dependency"),
        "{stderr}"
    )?;
    ensure!(stderr.contains("serde_json"), "{stderr}")?;
    Ok(())
}

#[test]
fn path_aliased_forbidden_ui_dependency_fails_target_crate() -> TestResult {
    let workspace = workspace_with_dependency_line(
        "ui = { path = \"../vb_ui_makepad\" }\n",
        ("vb_ui_makepad", "ui"),
    )?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(stderr.contains("forbidden UI dependency"), "{stderr}")?;
    ensure!(stderr.contains("vb_ui_makepad"), "{stderr}")?;
    Ok(())
}

#[test]
fn forbidden_runtime_format_dependency_fails_through_a_helper_crate() -> TestResult {
    let line = "helper = { path = \"../helper\" }\n";
    let workspace = workspace_with_dependency_line(line, ("serde_json", "serde_json"))?;
    write_package(
        workspace.path(),
        "crates/helper",
        "[package]\nname = \"helper\"\nedition = \"2024\"\n[ dependencies ]\nserde_json = { path = \"../serde_json\" }\n",
    )?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(
        stderr.contains("forbidden runtime format dependency"),
        "{stderr}"
    )?;
    ensure!(stderr.contains("[\"serde_json\"]"), "{stderr}")?;
    Ok(())
}

#[test]
fn cfg_kani_in_the_cargo_configuration_fails() -> TestResult {
    let workspace = workspace_with(None, None)?;
    write_file(
        &workspace.path().join(".cargo/config.toml"),
        "[build]\nrustflags = [\"--cfg\", \"kani\"]\n",
    )?;
    let output = run_assertions(workspace.path())?;
    let stderr = stderr_text(&output);
    ensure!(!output.status.success())?;
    ensure!(stderr.contains("sets cfg(kani)"), "{stderr}")?;
    Ok(())
}
