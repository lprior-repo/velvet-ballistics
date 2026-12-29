use super::*;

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
    fs::remove_dir(fixture.0.join("crates/vb_runtime/src"))?;
    let output = fixture.run()?;
    try_assert_eq!(output.status.code(), Some(1))?;
    ensure!(String::from_utf8_lossy(&output.stderr).contains("HotpathScanInvalidPath:"))?;
    Ok(())
}

#[test]
fn missing_crate_root_fails_when_crate_directory_is_absent()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::new("missing-crate-root")?;
    fs::remove_dir_all(fixture.0.join("crates/vb_runtime"))?;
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
