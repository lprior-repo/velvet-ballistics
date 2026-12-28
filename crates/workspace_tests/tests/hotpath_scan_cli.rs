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

#[test]
fn additional_arguments_leave_empty_root_scan_unchanged()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("empty")?;
    assert_output(fixture.run()?, 0, &summary(0, 0, 0), "")?;
    assert_output(
        fixture
            .command()
            .arg("--unused")
            .output()
            .map_err(|error| format!("scanner: {error:?}"))?,
        0,
        &summary(0, 0, 0),
        "",
    )?;

    Ok(())
}

#[test]
fn invalid_invocation_requires_a_manifest_file_and_crates_directory()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("invalid-root")?;
    for (name, manifest_file, crates_dir) in [
        ("bad-manifest", false, true),
        ("bad-crates", true, false),
        ("both-invalid", false, false),
    ] {
        let dir = fixture.0.join(name);
        fs::create_dir(&dir).map_err(|error| format!("invalid-root fixture: {error:?}"))?;
        if manifest_file {
            fs::write(dir.join("Cargo.toml"), "")
                .map_err(|error| format!("manifest file: {error:?}"))?;
        } else {
            fs::create_dir(dir.join("Cargo.toml"))
                .map_err(|error| format!("manifest directory: {error:?}"))?;
        }
        if crates_dir {
            fs::create_dir(dir.join("crates"))
                .map_err(|error| format!("crates directory: {error:?}"))?;
        } else {
            fs::write(dir.join("crates"), "not a directory")
                .map_err(|error| format!("crates file: {error:?}"))?;
        }
        assert_output(
            fixture
                .command()
                .current_dir(dir)
                .output()
                .map_err(|error| format!("scanner: {error:?}"))?,
            64,
            "",
            "InvalidInvocation: run from repository root\n",
        )?;
    }

    Ok(())
}

#[test]
fn all_tokens_are_substrings_and_emitted_in_contract_order()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("tokens")?;
    let rel = "crates/vb_core/src/types.rs";
    let text = "HashMapSuffix IndexMap IndexSet BTreeMap std::sync::mpsc mpsc::channel(";
    fixture.file(rel, text.as_bytes())?;
    let mut expected = format!("ClassifiedPath|hot|{rel}\n");
    for token in [
        "HashMap",
        "IndexMap",
        "IndexSet",
        "BTreeMap",
        "std::sync::mpsc",
        "mpsc::channel",
        "channel(",
    ] {
        expected.push_str(&format!("ViolationFound|{token}|{rel}|line=1|{text}\n"));
    }
    expected.push_str(&summary(1, 7, 0));
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn paths_use_component_order_within_each_root_and_fixed_root_order()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("order")?;
    let paths = [
        "crates/vb_core/src/a/z.rs",
        "crates/vb_core/src/a-.rs",
        "crates/vb_core/src/z.rs",
        "crates/vb_runtime/src/m.rs",
        "crates/vb_storage/src/b.rs",
        "crates/vb_ipc/src/a.rs",
    ];
    for rel in paths.iter().rev() {
        fixture.file(rel, b"")?;
    }
    let expected = paths
        .iter()
        .map(|rel| format!("ClassifiedPath|hot|{rel}\n"))
        .collect::<String>()
        + &summary(6, 0, 0);
    assert_output(fixture.run()?, 0, &expected, "")?;

    Ok(())
}

#[test]
fn every_cold_token_is_reported_without_reading_cold_contents()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("cold")?;
    let mut paths = [
        "diagnostic",
        "diagnostics",
        "fixture",
        "fixtures",
        "harness",
        "kani",
        "loom",
        "proof",
        "property",
        "proptest",
        "proptests",
        "support",
        "test",
        "tests",
        "verification",
    ]
    .map(|name| format!("crates/vb_core/src/{name}/data.rs"));
    for rel in &paths {
        fixture.file(rel, &[0xff])?;
    }
    paths.sort();
    let expected = paths
        .iter()
        .map(|rel| format!("ClassifiedPath|cold|{rel}\n"))
        .collect::<String>()
        + &summary(15, 0, 0);
    assert_output(fixture.run()?, 0, &expected, "")?;

    Ok(())
}

#[test]
fn cold_tokens_require_exact_case_and_word_boundaries()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("cold-boundaries")?;
    fixture.file("crates/vb_core/src/Tests.rs", b"HashMap")?;
    fixture.file("crates/vb_core/src/contest.rs", b"HashMap")?;
    fixture.file("crates/vb_core/src/test-plan.rs", b"HashMap")?;
    let expected = concat!(
        "ClassifiedPath|hot|crates/vb_core/src/Tests.rs\n",
        "ClassifiedPath|hot|crates/vb_core/src/contest.rs\n",
        "ClassifiedPath|cold|crates/vb_core/src/test-plan.rs\n",
        "ViolationFound|HashMap|crates/vb_core/src/Tests.rs|line=1|HashMap\n",
        "ViolationFound|HashMap|crates/vb_core/src/contest.rs|line=1|HashMap\n"
    )
    .to_owned()
        + &summary(3, 2, 0);
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn duplicate_allowances_and_repeated_text_count_once_per_matching_line()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("allow")?;
    let rel = "crates/vb_core/src/types.rs";
    fixture.file(rel, b"HashMap HashMap\nHashMap")?;
    let entry = format!("{rel}|HashMap|owner=|reviewed_by=|test=|reason=\n");
    fixture.file("scripts/hotpath-scan.allow", entry.repeat(2).as_bytes())?;
    let expected = format!(
        "ClassifiedPath|hot|{rel}\nJustifiedException|HashMap|{rel}|line=1\nJustifiedException|HashMap|{rel}|line=2\n"
    ) + &summary(1, 0, 2);
    assert_output(fixture.run()?, 0, &expected, "")?;

    Ok(())
}

#[test]
fn allowances_match_the_full_path_and_only_the_named_token()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("allow-path")?;
    let rel = "crates/vb_core/src/types.rs";
    fixture.file(rel, b" HashMap\t IndexMap  ")?;
    fixture.file(
        "scripts/hotpath-scan.allow",
        concat!(
            "crates/vb_runtime/src/types.rs|HashMap|owner=|reviewed_by=|test=|reason=\n",
            "crates/vb_core/src/types.rs|IndexMap|owner=|reviewed_by=|test=|reason=\n"
        )
        .as_bytes(),
    )?;
    let expected = format!(
        "ClassifiedPath|hot|{rel}\nJustifiedException|IndexMap|{rel}|line=1\nViolationFound|HashMap|{rel}|line=1|HashMap IndexMap\n"
    ) + "UnusedAllowance|HashMap|crates/vb_runtime/src/types.rs\n"
        + &summary(1, 2, 1);
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn malformed_allowances_fail_before_classification_with_exact_diagnostics()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let cases = [
        (
            "wrong",
            "MalformedException",
            "expected path|token|owner=...|reviewed_by=...|test=...|reason=...",
        ),
        (
            "crates/*.rs|HashMap|owner=|reviewed_by=|test=|reason=",
            "OverbroadException",
            "path must be exact crates/*/src/*.rs",
        ),
        (
            "crates/a.rs|Unknown|owner=|reviewed_by=|test=|reason=",
            "UnknownTokenException",
            "token must be one of HashMap,IndexMap,IndexSet,BTreeMap,std::sync::mpsc,mpsc::channel,channel(",
        ),
        (
            "crates/a.rs|HashMap| owner=|reviewed_by=|test=|reason=",
            "MalformedException",
            "missing owner/reviewed_by/test/reason",
        ),
    ];
    for (entry, category, detail) in cases {
        let fixture = Fixture::new(category)?;
        fixture.file("crates/vb_core/src/types.rs", b"HashMap")?;
        fixture.file(
            "scripts/hotpath-scan.allow",
            format!("\n# comment\n{entry}\n").as_bytes(),
        )?;
        assert_output(
            fixture.run()?,
            3,
            "",
            &format!("{category}: scripts/hotpath-scan.allow:3 {detail}\n"),
        )?;
    }

    Ok(())
}

#[test]
fn exception_policy_preserves_prefix_only_metadata_and_outer_whitespace()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("allow-prefix")?;
    fixture.file(
        "scripts/hotpath-scan.allow",
        b"  crates/a.rs|HashMap|owner=|reviewed_by=|test=|reason=  \n",
    )?;
    assert_output(
        fixture.run()?,
        2,
        "UnusedAllowance|HashMap|crates/a.rs\nScanSummary|hot_roots=vb_core,vb_runtime,vb_storage,vb_ipc|classified=0|violations=1|justified=0\n",
        "",
    )?;

    Ok(())
}

#[test]
fn first_double_slash_is_stripped_even_inside_a_literal()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("comments")?;
    let rel = "crates/vb_core/src/comments.rs";
    fixture.file(
        rel,
        b"// HashMap\nlet url = \"http://HashMap\";\n/* HashMap */\nHashMapSuffix\n",
    )?;
    let expected = format!(
        "ClassifiedPath|hot|{rel}\nViolationFound|HashMap|{rel}|line=3|/* HashMap */\nViolationFound|HashMap|{rel}|line=4|HashMapSuffix\n"
    ) + &summary(1, 2, 0);
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn mixed_line_separators_preserve_source_line_numbers()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("newlines")?;
    let rel = "crates/vb_core/src/lines.rs";
    fixture.file(
        rel,
        "HashMap\r\nIndexMap\rIndexSet\nBTreeMap\u{2028}channel(".as_bytes(),
    )?;
    let mut expected = format!("ClassifiedPath|hot|{rel}\n");
    for (line, token) in [
        (1, "HashMap"),
        (2, "IndexMap"),
        (3, "IndexSet"),
        (4, "BTreeMap"),
        (5, "channel("),
    ] {
        expected.push_str(&format!(
            "ViolationFound|{token}|{rel}|line={line}|{token}\n"
        ));
    }
    expected.push_str(&summary(1, 5, 0));
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn directory_symlinks_are_not_followed_and_file_symlinks_are_scanned()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("links")?;
    let rel = "crates/vb_core/src";
    fixture.file(&format!("{rel}/good.rs"), b"HashMap")?;
    std::os::unix::fs::symlink(".", fixture.0.join(rel).join("cycle"))
        .map_err(|error| format!("directory link: {error:?}"))?;
    std::os::unix::fs::symlink("good.rs", fixture.0.join(rel).join("alias.rs"))
        .map_err(|error| format!("file link: {error:?}"))?;
    let expected = format!(
        "ClassifiedPath|hot|{rel}/alias.rs\nClassifiedPath|hot|{rel}/good.rs\nViolationFound|HashMap|{rel}/alias.rs|line=1|HashMap\nViolationFound|HashMap|{rel}/good.rs|line=1|HashMap\n"
    ) + &summary(2, 2, 0);
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn dot_rs_is_included_in_the_source_glob() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("dot-rs")?;
    let rel = "crates/vb_core/src/.rs";
    fixture.file(rel, b"HashMap")?;
    let expected =
        format!("ClassifiedPath|hot|{rel}\nViolationFound|HashMap|{rel}|line=1|HashMap\n")
            + &summary(1, 1, 0);
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn unreadable_source_content_fails_closed_without_a_summary()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("invalid-utf8")?;
    fixture.file("crates/vb_core/src/bad.rs", &[0xff])?;
    let output = fixture.run()?;
    try_assert_eq!(output.status.code(), Some(1))?;
    try_assert_eq!(
        output.stdout,
        b"ClassifiedPath|hot|crates/vb_core/src/bad.rs\n"
    )?;
    ensure!(String::from_utf8_lossy(&output.stderr).starts_with("HotpathScanIoError:"))?;

    Ok(())
}

#[test]
fn failed_stdout_is_an_operational_failure() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let fixture = Fixture::new("full-output")?;
    let full = fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .map_err(|error| format!("full device: {error:?}"))?;
    let output = fixture
        .command()
        .stdout(full)
        .output()
        .map_err(|error| format!("scanner: {error:?}"))?;
    try_assert_eq!(output.status.code(), Some(1))?;
    ensure!(String::from_utf8_lossy(&output.stderr).starts_with("HotpathScanIoError:"))?;

    Ok(())
}

#[test]
fn legacy_control_whitespace_is_trimmed_tokenized_and_collapsed()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("control-whitespace")?;
    let hot = "crates/vb_core/src/hot.rs";
    let cold = "crates/vb_core/src/test\u{1f}helpers.rs";
    fixture.file(hot, "HashMap\u{1f}IndexMap".as_bytes())?;
    fixture.file(cold, b"HashMap")?;
    fixture.file(
        "scripts/hotpath-scan.allow",
        format!("\u{1f}{hot}|HashMap|owner=|reviewed_by=|test=|reason=\u{1f}\n").as_bytes(),
    )?;
    let expected = format!(
        "ClassifiedPath|hot|{hot}\nJustifiedException|HashMap|{hot}|line=1\nClassifiedPath|cold|{cold}\nViolationFound|IndexMap|{hot}|line=1|HashMap IndexMap\n"
    ) + &summary(2, 1, 1);
    assert_output(fixture.run()?, 2, &expected, "")?;

    Ok(())
}

#[test]
fn missing_src_root_fails_when_crate_directory_exists()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("missing-root")?;
    fs::create_dir(fixture.0.join("crates/vb_runtime"))?;
    let output = fixture.run()?;
    try_assert_eq!(output.status.code(), Some(1))?;
    ensure!(String::from_utf8_lossy(&output.stderr).contains("HotpathScanInvalidPath:"))?;
    Ok(())
}

#[test]
fn unused_allowance_is_reported_and_fails() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("unused-allow")?;
    let rel = "crates/vb_core/src/types.rs";
    fixture.file(rel, b"HashMap")?;
    fixture.file(
        "scripts/hotpath-scan.allow",
        format!("{rel}|IndexMap|owner=|reviewed_by=|test=|reason=\n").as_bytes(),
    )?;
    let expected = format!(
        "ClassifiedPath|hot|{rel}\nViolationFound|HashMap|{rel}|line=1|HashMap\nUnusedAllowance|IndexMap|{rel}\n"
    ) + &summary(1, 2, 0);
    assert_output(fixture.run()?, 2, &expected, "")?;
    Ok(())
}
