use super::*;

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

#[path = "hotpath_scan_cli_cases_part2.rs"]
mod hotpath_scan_cli_cases_part2;
