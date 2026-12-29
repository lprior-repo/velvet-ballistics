use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| format!("clock: {error:?}"))?
            .as_nanos();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.evidence/hotpath-cli")
            .join(format!("{name}-{}-{stamp}", std::process::id()));
        fs::create_dir_all(dir.parent().ok_or("parent")?)
            .map_err(|error| format!("parent directory: {error:?}"))?;
        fs::create_dir(&dir).map_err(|error| format!("fresh fixture directory: {error:?}"))?;
        let fixture = Self(dir);
        fixture.file("Cargo.toml", b"")?;
        fs::create_dir(fixture.0.join("crates"))
            .map_err(|error| format!("crates directory: {error:?}"))?;
        for crate_name in ["vb_core", "vb_runtime", "vb_storage", "vb_ipc"] {
            fs::create_dir_all(fixture.0.join("crates").join(crate_name).join("src"))
                .map_err(|error| format!("crate source directory: {error:?}"))?;
        }
        Ok(fixture)
    }

    fn file(
        &self,
        name: &str,
        contents: &[u8],
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().ok_or("parent")?)
            .map_err(|error| format!("file parent: {error:?}"))?;
        fs::write(file, contents).map_err(|error| format!("fixture file: {error:?}"))?;

        Ok(())
    }

    fn run(&self) -> std::result::Result<Output, Box<dyn std::error::Error>> {
        Ok(self
            .command()
            .output()
            .map_err(|error| format!("scanner runs: {error:?}"))?)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hotpath-scan"));
        command.current_dir(&self.0);
        command
    }
}

fn summary(classified: usize, violations: usize, justified: usize) -> String {
    format!(
        "ScanSummary|hot_roots=vb_core,vb_runtime,vb_storage,vb_ipc|classified={classified}|violations={violations}|justified={justified}\n"
    )
}

fn assert_output(
    output: Output,
    code: i32,
    stdout: &str,
    stderr: &str,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    try_assert_eq!(output.status.code(), Some(code))?;
    try_assert_eq!(
        String::from_utf8(output.stdout).map_err(|error| format!("UTF-8 stdout: {error:?}"))?,
        stdout
    )?;
    try_assert_eq!(
        String::from_utf8(output.stderr).map_err(|error| format!("UTF-8 stderr: {error:?}"))?,
        stderr
    )?;

    Ok(())
}

mod hotpath_scan_cli_cases;

#[test]
fn every_missing_root_stops_before_any_classification() -> Result<(), Box<dyn std::error::Error>> {
    for missing in ["vb_core", "vb_runtime", "vb_storage", "vb_ipc"] {
        let fixture = Fixture::new("partial")?;
        let path = fixture
            .0
            .canonicalize()?
            .join(format!("crates/{missing}/src"));
        fs::remove_dir(&path)?;
        let other = if missing == "vb_core" {
            "vb_ipc"
        } else {
            "vb_core"
        };
        fixture.file(&format!("crates/{other}/src/lib.rs"), b"HashMap")?;
        let error = format!("HotpathScanInvalidPath: {}\n", path.display());
        assert_output(fixture.run()?, 1, "", &error)?;
    }
    Ok(())
}

#[test]
fn stale_allowance_alone_fails_a_complete_scan() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("unused-only")?;
    let file = "crates/vb_core/src/lib.rs";
    fixture.file(file, b"HashMap")?;
    fixture.file(
        "scripts/hotpath-scan.allow",
        format!("{file}|HashMap|owner=core|reviewed_by=team|test=scan|reason=fixture\n").as_bytes(),
    )?;
    try_assert_eq!(fixture.run()?.status.code(), Some(0))?;
    fixture.file(file, b"")?;
    let expected =
        format!("ClassifiedPath|hot|{file}\nUnusedAllowance|HashMap|{file}\n") + &summary(1, 1, 0);
    assert_output(fixture.run()?, 2, &expected, "")
}

#[cfg(unix)]
#[test]
fn redirected_crate_or_source_root_cannot_stand_in_for_missing_sources()
-> Result<(), Box<dyn std::error::Error>> {
    for rel in ["crates/vb_core", "crates/vb_core/src"] {
        let fixture = Fixture::new("redirected-root")?;
        let root = fixture.0.canonicalize()?;
        let redirected = root.join(rel);
        fs::rename(&redirected, root.join("original"))?;
        fs::create_dir_all(root.join("empty/src"))?;
        std::os::unix::fs::symlink(root.join("empty"), redirected)?;
        let expected = root.join("crates/vb_core/src");
        let error = format!("HotpathScanInvalidPath: {}\n", expected.display());
        assert_output(fixture.run()?, 1, "", &error)?;
    }
    Ok(())
}

#[test]
fn allowance_cannot_traverse_or_alias_source_components() -> Result<(), Box<dyn std::error::Error>>
{
    for alias in ["../src/", "./", "/"] {
        let fixture = Fixture::new("aliased-allowance")?;
        let row = format!(
            "crates/vb_core/src/{alias}lib.rs|HashMap|owner=core|reviewed_by=team|test=scan|reason=fixture\n"
        );
        fixture.file("scripts/hotpath-scan.allow", row.as_bytes())?;
        assert_output(
            fixture.run()?,
            3,
            "",
            "OverbroadException: scripts/hotpath-scan.allow:1 path must be exact crates/*/src/*.rs\n",
        )?;
    }
    Ok(())
}
