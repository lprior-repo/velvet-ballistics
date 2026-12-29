use super::*;
use std::fs;
use std::path::Path;
use std::process::Output;

fn write_spec(root: &Path, citation: &str, symbol: &str) -> TestResult {
    write_file(
        root,
        "verification/verus/test_spec.rs",
        &format!("// See {citation} for {symbol}\n"),
    )?;
    Ok(())
}

fn counts(output: &Output, checks: usize, failures: usize) -> TestResult {
    let stdout = stdout_str(output)?;
    assert!(stdout.contains(&format!(
        "test_spec.rs: {checks} checks, {failures} failures"
    )));
    assert!(stdout.contains(&format!("TOTAL: {checks} checks, {failures} failures")));
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn python_unit_separator_missing_comment_matches_normal_control() -> TestResult {
    let root = make_fixture_dir("python-whitespace")?;
    for prefix in ["", "\u{001f}"] {
        write_file(
            &root,
            "verification/verus/test_spec.rs",
            &format!("{prefix}// See crates/missing/src/lib.rs:1 for Widget\n"),
        )?;
        let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
        check_fail(
            &output,
            "line 1: cited file missing: crates/missing/src/lib.rs",
        )?;
        counts(&output, 0, 1)?;
    }
    Ok(())
}

#[test]
fn adjacent_citations_resume_after_previous_match() -> TestResult {
    let root = make_fixture_dir("adjacent-citations")?;
    write_file(&root, "a.rs", "pub fn Widget() {}\n")?;
    write_file(&root, "b.rs", "pub fn Widget() {}\n")?;
    for delimiter in ["", " "] {
        write_spec(&root, &format!("a.rs:1{delimiter}b.rs:1"), "Widget")?;
        let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
        check_pass(&output, "test_spec.rs", 2)?;
        counts(&output, 2, 0)?;
    }
    Ok(())
}

#[test]
fn ordinary_absolute_path_cannot_reset_verus_prefix() -> TestResult {
    let outer = make_fixture_dir("absolute-citation")?;
    let outside = write_file(&outer, "outside.rs", "fn Outsidesymbol() {}\n")?;
    let root = outer.join("repo");
    write_file(
        &root,
        "verification/verus/relative/source.rs",
        "fn Outsidesymbol() {}\n",
    )?;
    write_spec(&root, "relative/source.rs:1", "Outsidesymbol")?;
    check_pass(
        &run_scanner(&root, &["verification/verus/test_spec.rs"])?,
        "test_spec.rs",
        1,
    )?;
    write_spec(&root, &format!("{}:1", outside.display()), "Outsidesymbol")?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(
        &output,
        &format!("ambiguous/unresolvable short path {}", outside.display()),
    )?;
    counts(&output, 0, 1)
}

#[test]
fn verus_competing_suffix_requires_explicit_path() -> TestResult {
    let root = make_fixture_dir("verus-priority")?;
    write_file(&root, "crates/z/src/main.rs", "fn Zebrasignal() {}\n")?;
    write_file(&root, "crates/a/src/main.rs", "fn Alphasignal() {}\n")?;
    write_file(
        &root,
        "verification/verus/src/main.rs",
        "fn Omegasignal() {}\n",
    )?;
    for symbol in ["Omegasignal", "Alphasignal", "Zebrasignal"] {
        write_spec(&root, "src/main.rs:1", symbol)?;
        let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
        check_fail(&output, "ambiguous/unresolvable short path src/main.rs")?;
        counts(&output, 0, 1)?;
    }
    write_spec(&root, "verification/verus/src/main.rs:1", "Omegasignal")?;
    check_pass(
        &run_scanner(&root, &["verification/verus/test_spec.rs"])?,
        "test_spec.rs",
        1,
    )?;
    write_spec(&root, "verification/verus/src/main.rs:1", "Alphasignal")?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(
        &output,
        "verification/verus/src/main.rs:1-1 span contains none of context idents",
    )?;
    counts(&output, 1, 1)
}

#[test]
fn registry_fallback_rejects_two_indexes_but_literal_wins() -> TestResult {
    let root = make_fixture_dir("registry-two-indexes")?;
    write_file(
        &root,
        "cargo-home/registry/src/index-z/forge-1.2.3/src/lib.rs",
        "fn Zebrasignal() {}\n",
    )?;
    write_file(
        &root,
        "cargo-home/registry/src/index-a/forge-1.2.3/src/lib.rs",
        "fn Alphasignal() {}\n",
    )?;
    write_file(
        &root,
        "Cargo.lock",
        "name = \"forge\"\nversion = \"1.2.3\"\n",
    )?;
    write_spec(
        &root,
        "/.cargo/registry/src/missing-index/forge-1.2.3/src/lib.rs:1",
        "Zebrasignal",
    )?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(
        &output,
        "line 1: registry path ambiguous across 2 index-hash dirs",
    )?;
    counts(&output, 0, 1)?;
    write_spec(
        &root,
        "/.cargo/registry/src/index-z/forge-1.2.3/src/lib.rs:1",
        "Zebrasignal",
    )?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_pass(&output, "test_spec.rs", 1)?;
    counts(&output, 1, 0)?;
    write_spec(
        &root,
        "/.cargo/registry/src/index-z/forge-1.2.3/src/./lib.rs:1 /.cargo/registry/src/index-z/forge-1.2.3/src//lib.rs:1",
        "Zebrasignal",
    )?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_pass(&output, "test_spec.rs", 1)?;
    counts(&output, 1, 0)
}

pub(super) fn ambiguous_suffix_is_refused() -> TestResult {
    let root = make_fixture_dir("suffix-ambiguous")?;
    write_file(&root, "crates/z/src/main.rs", "fn Zebrasignal() {}\n")?;
    write_file(&root, "crates/a/src/main.rs", "fn Alphasignal() {}\n")?;
    for symbol in ["Zebrasignal", "Alphasignal"] {
        write_spec(&root, "src/main.rs:1", symbol)?;
        let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
        check_fail(&output, "ambiguous/unresolvable short path src/main.rs")?;
        counts(&output, 0, 1)?;
    }
    Ok(())
}

#[test]
fn shallow_match_does_not_hide_a_nested_one() -> TestResult {
    let root = make_fixture_dir("suffix-shallow-and-deep")?;
    write_file(&root, "crates/z/src/main.rs", "fn Zebrasignal() {}\n")?;
    write_file(&root, "crates/z/src/a/src/main.rs", "fn Alphasignal() {}\n")?;
    write_spec(&root, "src/main.rs:1", "Zebrasignal")?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(&output, "ambiguous/unresolvable short path src/main.rs")?;
    counts(&output, 0, 1)
}

#[test]
fn the_words_of_the_cited_path_vouch_for_nothing() -> TestResult {
    let root = make_fixture_dir("path-words")?;
    write_file(
        &root,
        "crates/queue/flush.rs",
        "fn unrelated_thing(flush: u8) {}\n",
    )?;
    write_spec(&root, "crates/queue/flush.rs:1", "lease_expiry_kernel")?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(&output, "it defines [\"unrelated_thing\"]")?;
    counts(&output, 1, 1)
}

#[test]
fn mirrors_below_the_top_directory_are_audited() -> TestResult {
    let root = make_fixture_dir("nested-mirror")?;
    write_file(&root, "crates/a/lib.rs", "fn right() {}\nfn moved() {}\n")?;
    write_file(
        &root,
        "verification/verus/inner/deep/mirror.rs",
        "// crates/a/lib.rs:1 for moved\n",
    )?;
    check_fail(&run_scanner(&root, &[])?, "inner/deep/mirror.rs: line 1")?;
    write_file(
        &root,
        "scripts/spec-citations-stale.txt",
        "verification/verus/inner/deep/mirror.rs|crates/a/lib.rs:1-1\n",
    )?;
    assert_eq!(run_scanner(&root, &[])?.status.code(), Some(0));
    write_file(&root, "crates/a/lib.rs", "fn moved() {}\n")?;
    check_fail(&run_scanner(&root, &[])?, "not wrong any more")
}

#[test]
fn suffix_requires_literal_leading_slash_in_indexed_relative_path() -> TestResult {
    let root = make_fixture_dir("suffix-slash-boundary")?;
    write_file(&root, "src/main.rs", "fn Rootsymbol() {}\n")?;
    write_spec(&root, "src/main.rs:1", "Rootsymbol")?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(&output, "ambiguous/unresolvable short path src/main.rs")?;
    counts(&output, 0, 1)?;
    write_file(&root, "crates/z/src/main.rs", "fn Nestedsymbol() {}\n")?;
    write_spec(&root, "src/main.rs:1", "Nestedsymbol")?;
    check_pass(
        &run_scanner(&root, &["verification/verus/test_spec.rs"])?,
        "test_spec.rs",
        1,
    )
}

#[test]
fn rs_named_directory_participates_in_basename_ambiguity() -> TestResult {
    let root = make_fixture_dir("directory-rs-match")?;
    write_file(&root, "crates/data.rs", "fn Widget() {}\n")?;
    fs::create_dir_all(root.join("specs/data.rs"))?;
    write_spec(&root, "data.rs:1", "Widget")?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_fail(&output, "ambiguous/unresolvable short path data.rs")?;
    counts(&output, 0, 1)
}

#[test]
fn explicit_path_spelling_keeps_original_string_dedup_identity() -> TestResult {
    let root = make_fixture_dir("explicit-spelling-identity")?;
    write_file(&root, "crates/test/main.rs", "fn Widget() {}\n")?;
    write_file(
        &root,
        "verification/verus/test_spec.rs",
        "// crates/test/main.rs:1 crates/test/./main.rs:1 crates/test//main.rs:1 crates/test/main.rs:1-1 for Widget\n",
    )?;
    let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
    check_pass(&output, "test_spec.rs", 3)?;
    counts(&output, 3, 0)
}

#[test]
fn a_wrong_citation_fails_wherever_the_comment_stands() -> TestResult {
    let root = make_fixture_dir("citation-forms")?;
    make_basic_workspace(&root)?;
    let cited = "crates/test/src/main.rs";
    for text in [
        format!("/*\n {cited}:100 make_widget\n*/\n"),
        format!("fn make_widget() {{}} // {cited}:100\n"),
        format!("// {cited}#L100 make_widget\n"),
        format!("// {cited} line 100 make_widget\n"),
        format!("// {cited}, lines 1-100 make_widget\n"),
    ] {
        write_file(&root, "verification/verus/test_spec.rs", &text)?;
        let output = run_scanner(&root, &["verification/verus/test_spec.rs"])?;
        check_fail(&output, "out of range")?;
    }
    Ok(())
}
