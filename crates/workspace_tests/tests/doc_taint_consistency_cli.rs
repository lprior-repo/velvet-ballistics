use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use tempfile::Builder;

const BINARY: &str = env!("CARGO_BIN_EXE_check-doc-taint-consistency");

#[test]
fn actual_master_passes_but_losing_finish_taint_fails() -> Result<(), Box<dyn std::error::Error>> {
    let master = include_str!("../../../velvet-ballistics-MASTER.md");
    assert_success(master)?;
    assert_failure(
        &master.replace("Finished(SlotValue, Taint)", "Finished(SlotValue)"),
        &[
            "stale finish signal missing taint",
            "missing finish signal taint wording",
        ],
    )
}

fn fixture_dir() -> std::result::Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/doc-taint-tests");
    fs::create_dir_all(&root).map_err(|error| format!("create fixture root: {error:?}"))?;
    Ok(Builder::new()
        .prefix("vb-taint-test-")
        .tempdir_in(&root)
        .map_err(|error| format!("temp dir: {error:?}"))?)
}

struct TestDoc {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

impl TestDoc {
    fn new(content: &str) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let dir = fixture_dir()?;
        let path = dir.path().join("velvet-ballistics-MASTER.md");
        fs::write(&path, content).map_err(|error| format!("write doc: {error:?}"))?;
        Ok(Self { _dir: dir, path })
    }

    fn new_non_utf8() -> std::result::Result<Self, Box<dyn std::error::Error>> {
        let dir = fixture_dir()?;
        let path = dir.path().join("velvet-ballistics-MASTER.md");
        let mut f = fs::File::create(&path).map_err(|error| format!("create doc: {error:?}"))?;
        f.write_all(&[0x80, 0x81, 0x82])
            .map_err(|error| format!("write bytes: {error:?}"))?;
        Ok(Self { _dir: dir, path })
    }

    fn path_str(&self) -> std::result::Result<&str, Box<dyn std::error::Error>> {
        Ok(self.path.to_str().ok_or("path is utf-8")?)
    }
}

fn run_checker(
    args: &[&str],
) -> std::result::Result<std::process::Output, Box<dyn std::error::Error>> {
    Ok(Command::new(BINARY)
        .args(args)
        .output()
        .map_err(|error| format!("run checker: {error:?}"))?)
}

fn assert_success(content: &str) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = TestDoc::new(content)?;
    let result = run_checker(&[doc.path_str()?])?;
    try_assert_eq!(result.status.code(), Some(0), "expected exit 0")?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(
        stdout,
        "doc taint consistency: PASS\n",
        "unexpected stdout: {:?}",
        stdout
    )?;
    try_assert_eq!(stderr, "", "unexpected stderr: {:?}", stderr)?;

    Ok(())
}

fn assert_failure(
    content: &str,
    expected_reasons: &[&str],
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = TestDoc::new(content)?;
    let result = run_checker(&[doc.path_str()?])?;
    try_assert_eq!(result.status.code(), Some(1), "expected exit 1")?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "", "expected empty stdout, got: {:?}", stdout)?;
    let expected = format!(
        "doc taint consistency: FAIL\n{}",
        expected_reasons
            .iter()
            .map(|r| format!("- {}\n", r))
            .collect::<String>()
    );
    try_assert_eq!(
        stderr,
        expected,
        "stderr mismatch.\nexpected:\n{:?}\ngot:\n{:?}",
        expected,
        stderr
    )?;

    Ok(())
}

#[test]
fn missing_argument_prints_usage_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let result = run_checker(&[])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(
        stderr,
        "usage: check-doc-taint-consistency velvet-ballistics-MASTER.md\n"
    )?;

    Ok(())
}

#[test]
fn too_many_arguments_prints_usage_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = TestDoc::new("clean")?;
    let result = run_checker(&[doc.path_str()?, "extra"])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(
        stderr,
        "usage: check-doc-taint-consistency velvet-ballistics-MASTER.md\n"
    )?;

    Ok(())
}

#[test]
fn wrong_filename_fails_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = fixture_dir()?;
    let path = dir.path().join("wrong-name.md");
    fs::write(&path, "clean doc").map_err(|error| format!("write: {error:?}"))?;
    let path_str = path.to_str().ok_or("path")?;
    let expected = format!(
        "error: expected velvet-ballistics-MASTER.md, got {}\n",
        path_str
    );
    let result = run_checker(&[path_str])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(stderr, expected)?;

    Ok(())
}

#[test]
fn nonexistent_file_fails_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = fixture_dir()?;
    let path = dir.path().join("velvet-ballistics-MASTER.md");
    let path_str = path.to_str().ok_or("path")?;
    let expected = format!("error: document not found: {}\n", path_str);
    let result = run_checker(&[path_str])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(stderr, expected)?;

    Ok(())
}

#[test]
fn directory_named_master_fails_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = fixture_dir()?;
    let master_dir = dir.path().join("velvet-ballistics-MASTER.md");
    fs::create_dir(&master_dir).map_err(|error| format!("create dir: {error:?}"))?;
    let path_str = master_dir.to_str().ok_or("path")?;
    let expected = format!("error: document not found: {}\n", path_str);
    let result = run_checker(&[path_str])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(stderr, expected)?;

    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn unreadable_file_fails_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = fixture_dir()?;
    let path = dir.path().join("velvet-ballistics-MASTER.md");
    std::os::unix::fs::symlink("/proc/self/mem", &path)
        .map_err(|error| format!("create unreadable file link: {error:?}"))?;
    ensure!(path.is_file(), "linked target must pass file validation")?;
    let detail = fs::read(&path).err().ok_or("expected failure")?;
    let path_str = path.to_str().ok_or("path")?;
    let expected = format!("error: cannot read {}: {}\n", path_str, detail);
    let result = run_checker(&[path_str])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(stderr, expected)?;

    Ok(())
}

#[test]
fn non_utf8_file_fails_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = TestDoc::new_non_utf8()?;
    let path_str = doc.path_str()?;
    let expected = format!(
        "error: invalid utf-8 in {}: invalid utf-8 sequence of 1 bytes from index 0\n",
        path_str
    );
    let result = run_checker(&[path_str])?;
    try_assert_eq!(result.status.code(), Some(2))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    try_assert_eq!(stderr, expected)?;

    Ok(())
}

#[test]
fn clean_document_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success(
        "EvalExpr joins operand taints.\nBuildObject joins field taints.\nBuildList joins item taints.\nFinished(SlotValue, Taint) is emitted.",
    )?;

    Ok(())
}

#[test]
fn document_with_required_finish_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("Finished(SlotValue, Taint) is the signal.")?;

    Ok(())
}

#[test]
fn document_with_only_node_names_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("EvalExpr\nBuildObject\nBuildList\nFinished(SlotValue, Taint) is emitted.")?;

    Ok(())
}

#[test]
fn lowercase_node_names_do_not_match_forbidden_phrases()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    for content in [
        "evalexpr Always Clean.\nFinished(SlotValue, Taint) is emitted.",
        "buildobject Always Clean.\nFinished(SlotValue, Taint) is emitted.",
        "buildlist Always Clean.\nFinished(SlotValue, Taint) is emitted.",
    ] {
        assert_success(content)?;
    }

    Ok(())
}

#[test]
fn case_variants_of_node_phrases_pass() -> std::result::Result<(), Box<dyn std::error::Error>> {
    for content in [
        "EvalExpr Always clean.\nFinished(SlotValue, Taint) is emitted.",
        "EvalExpr always clean.\nFinished(SlotValue, Taint) is emitted.",
        "EvalExpr No Taint join.\nFinished(SlotValue, Taint) is emitted.",
        "EvalExpr no taint JOIN of expression operands.\nFinished(SlotValue, Taint) is emitted.",
        "BuildObject Always clean.\nFinished(SlotValue, Taint) is emitted.",
        "BuildObject always clean.\nFinished(SlotValue, Taint) is emitted.",
        "BuildObject no JOIN of field taints.\nFinished(SlotValue, Taint) is emitted.",
        "BuildList Always clean.\nFinished(SlotValue, Taint) is emitted.",
        "BuildList always clean.\nFinished(SlotValue, Taint) is emitted.",
        "BuildList no JOIN of item taints.\nFinished(SlotValue, Taint) is emitted.",
    ] {
        assert_success(content)?;
    }

    Ok(())
}

#[test]
fn case_variants_of_vocabulary_literals_pass() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    for content in [
        "clean < Secret < DerivedFromSecret.\nFinished(SlotValue, Taint) is emitted.",
        "secret downgrades to Clean.\nFinished(SlotValue, Taint) is emitted.",
        "private taint level.\nFinished(SlotValue, Taint) is emitted.",
    ] {
        assert_success(content)?;
    }

    Ok(())
}

#[test]
fn empty_document_fails_missing_finish() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure("", &["missing finish signal taint wording"])?;

    Ok(())
}

#[test]
fn eval_expr_always_clean_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr Always Clean output.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn eval_expr_always_clean_lowercase_detected() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "EvalExpr always Clean output.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: EvalExpr stale taint wording: always Clean"],
    )?;

    Ok(())
}

#[test]
fn eval_expr_no_taint_join_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr No taint join of expression operands.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: EvalExpr stale taint wording: No taint join"],
    )?;

    Ok(())
}

#[test]
fn eval_expr_no_taint_join_lowercase_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr no taint join of expression operands.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: EvalExpr stale taint wording: no taint join of expression operands"],
    )?;

    Ok(())
}

#[test]
fn build_object_always_clean_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildObject Always Clean output.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildObject stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn build_object_always_clean_lowercase_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildObject always Clean output.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildObject stale taint wording: always Clean"],
    )?;

    Ok(())
}

#[test]
fn build_object_no_join_field_taints_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildObject does not perform no join of field taints.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildObject stale taint wording: no join of field taints"],
    )?;

    Ok(())
}

#[test]
fn build_list_always_clean_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildList Always Clean output.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildList stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn build_list_always_clean_lowercase_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildList always Clean output.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildList stale taint wording: always Clean"],
    )?;

    Ok(())
}

#[test]
fn build_list_no_join_item_taints_detected() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "BuildList no join of item taints.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildList stale taint wording: no join of item taints"],
    )?;

    Ok(())
}

#[test]
fn eval_expr_write_slot_without_write_slot_with_taint_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr uses write_slot but not write_slot_with_taint.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: EvalExpr stale taint wording: write_slot"],
    )?;

    Ok(())
}

#[test]
fn build_object_write_slot_without_write_slot_with_taint_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildObject uses write_slot but not write_slot_with_taint.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildObject stale taint wording: write_slot"],
    )?;

    Ok(())
}

#[test]
fn build_list_write_slot_without_write_slot_with_taint_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildList uses write_slot but not write_slot_with_taint.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: BuildList stale taint wording: write_slot"],
    )?;

    Ok(())
}

#[test]
fn eval_expr_write_slot_with_taint_ok() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("EvalExpr uses write_slot_with_taint.\nFinished(SlotValue, Taint) is emitted.")?;

    Ok(())
}

#[test]
fn multiple_stale_phrases_on_same_line_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr Always Clean No taint join.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "line 1: EvalExpr stale taint wording: Always Clean",
            "line 1: EvalExpr stale taint wording: No taint join",
        ],
    )?;

    Ok(())
}

#[test]
fn wrong_lattice_order_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Clean < Secret < DerivedFromSecret\nFinished(SlotValue, Taint) is emitted.",
        &["wrong lattice order"],
    )?;

    Ok(())
}

#[test]
fn secret_downgrade_claim_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Secret downgrades to Clean when copied.\nFinished(SlotValue, Taint) is emitted.",
        &["secret downgrade claim"],
    )?;

    Ok(())
}

#[test]
fn private_term_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "The Private taint level.\nFinished(SlotValue, Taint) is emitted.",
        &["unknown taint term"],
    )?;

    Ok(())
}

#[test]
fn tracks_secret_branch_condition_taint_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "The engine tracks secret branch-condition taint.\nFinished(SlotValue, Taint) is emitted.",
        &["control-flow taint conflation: tracks secret branch-condition taint"],
    )?;

    Ok(())
}

#[test]
fn tracks_branch_condition_taint_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "The engine tracks branch-condition taint.\nFinished(SlotValue, Taint) is emitted.",
        &["control-flow taint conflation: tracks branch-condition taint"],
    )?;

    Ok(())
}

#[test]
fn control_flow_detection_is_case_insensitive()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "The engine TRACKS SECRET BRANCH-CONDITION TAINT.\nFinished(SlotValue, Taint) is emitted.",
        &["control-flow taint conflation: tracks secret branch-condition taint"],
    )?;

    Ok(())
}

#[test]
fn stale_finish_signal_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Emit Finished(SlotValue) when done.",
        &[
            "stale finish signal missing taint",
            "missing finish signal taint wording",
        ],
    )?;

    Ok(())
}

#[test]
fn correct_finish_signal_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("Emit Finished(SlotValue, Taint) when done.")?;

    Ok(())
}

#[test]
fn finish_signal_with_comma_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("Emit Finished(SlotValue, Taint) when done.")?;

    Ok(())
}

#[test]
fn stale_finished_slotvalue_followed_by_comma_is_exempt()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("Signals: Finished(SlotValue), Finished(SlotValue, Taint), and other signals.")?;

    Ok(())
}

#[test]
fn exempt_match_followed_by_genuine_stale_match()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Old list: Finished(SlotValue), Finished(SlotValue, Taint).\nNew doc: Emit Finished(SlotValue) when done.",
        &["stale finish signal missing taint"],
    )?;

    Ok(())
}

#[test]
fn finish_rejection_contradiction_detected() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "On finish with Secret, emit rejection.\nFinished(SlotValue, Taint) is emitted.",
        &["finish rejection contradiction"],
    )?;

    Ok(())
}

#[test]
fn finish_rejection_contradiction_derived_detected()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "On finish with DerivedFromSecret, emit rejection.\nFinished(SlotValue, Taint) is emitted.",
        &["finish rejection contradiction"],
    )?;

    Ok(())
}

#[test]
fn finish_no_rejection_allowed() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success(
        "On finish with Secret, emit no rejection.\nFinished(SlotValue, Taint) is emitted.",
    )?;

    Ok(())
}

#[test]
fn finish_does_not_reject_allowed() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success(
        "On finish with Secret, does not reject.\nFinished(SlotValue, Taint) is emitted.",
    )?;

    Ok(())
}

#[test]
fn finish_not_reject_allowed() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success("On finish with Secret, not reject.\nFinished(SlotValue, Taint) is emitted.")?;

    Ok(())
}

#[test]
fn missing_finished_slotvalue_taint_detected() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "EvalExpr joins operand taints.\nBuildObject joins field taints.",
        &["missing finish signal taint wording"],
    )?;

    Ok(())
}

#[test]
fn findings_ordered_nodes_before_vocabulary_before_finish()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "EvalExpr Always Clean.\nClean < Secret < DerivedFromSecret\nFinished(SlotValue) when done.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    let node_pos = stderr.find("stale taint wording").ok_or("node finding")?;
    let vocab_pos = stderr.find("wrong lattice order").ok_or("vocab finding")?;
    ensure!(
        node_pos < vocab_pos,
        "Node findings must come before vocabulary findings"
    )?;

    Ok(())
}

#[test]
fn finish_findings_after_vocabulary_findings() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let doc = "EvalExpr joins operand taints.\nClean < Secret < DerivedFromSecret\nFinished(SlotValue) when done.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    let vocab_pos = stderr.find("wrong lattice order").ok_or("vocab finding")?;
    let finish_pos = stderr.find("stale finish signal").ok_or("finish finding")?;
    ensure!(
        vocab_pos < finish_pos,
        "Vocabulary findings must come before finish findings"
    )?;

    Ok(())
}

#[test]
fn multiple_distinct_findings_all_reported() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "EvalExpr Always Clean.\nBuildObject always Clean.\nPrivate taint.\nFinished(SlotValue) when done.",
        &[
            "line 1: EvalExpr stale taint wording: Always Clean",
            "line 2: BuildObject stale taint wording: always Clean",
            "unknown taint term",
            "stale finish signal missing taint",
            "missing finish signal taint wording",
        ],
    )?;

    Ok(())
}

#[test]
fn line_numbers_are_accurate() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "First line clean.\nSecond line EvalExpr Always Clean.\nThird line clean.\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    ensure!(
        stderr.contains("line 2: EvalExpr stale taint wording: Always Clean"),
        "Expected finding on line 2, got:\n{}",
        stderr
    )?;

    Ok(())
}

#[test]
fn node_order_within_line_is_eval_expr_build_object_build_list()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "EvalExpr always Clean. BuildObject Always Clean. BuildList no join of item taints.\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;

    let eval_pos = stderr.find("EvalExpr stale").ok_or("eval finding")?;
    let build_obj_pos = stderr
        .find("BuildObject stale")
        .ok_or("build object finding")?;
    let build_list_pos = stderr.find("BuildList stale").ok_or("build list finding")?;

    ensure!(
        eval_pos < build_obj_pos && build_obj_pos < build_list_pos,
        "Findings must be in node order: EvalExpr, BuildObject, BuildList"
    )?;

    Ok(())
}

#[test]
fn phrase_order_within_node_matches_declaration()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "EvalExpr no taint join of expression operands Always Clean.\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;

    let always_pos = stderr.find("Always Clean").ok_or("always clean finding")?;
    let no_join_pos = stderr
        .find("no taint join of expression operands")
        .ok_or("no join finding")?;

    ensure!(
        always_pos < no_join_pos,
        "Phrase order must match declaration: Always Clean before no taint join"
    )?;

    Ok(())
}

#[test]
fn lf_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\nLine 2 EvalExpr Always Clean.\nLine 3.\nFinished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn crlf_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\r\nLine 2 EvalExpr Always Clean.\r\nLine 3.\r\nFinished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn cr_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\rLine 2 EvalExpr Always Clean.\rLine 3.\rFinished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn form_feed_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{0c}Line 2 EvalExpr Always Clean.\u{0c}Line 3.\u{0c}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn vertical_tab_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{0b}Line 2 EvalExpr Always Clean.\u{0b}Line 3.\u{0b}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn information_separator_1_line_endings_handled()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{1c}Line 2 EvalExpr Always Clean.\u{1c}Line 3.\u{1c}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn information_separator_2_line_endings_handled()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{1d}Line 2 EvalExpr Always Clean.\u{1d}Line 3.\u{1d}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn information_separator_3_line_endings_handled()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{1e}Line 2 EvalExpr Always Clean.\u{1e}Line 3.\u{1e}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn next_line_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{85}Line 2 EvalExpr Always Clean.\u{85}Line 3.\u{85}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn line_separator_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Line 1.\u{2028}Line 2 EvalExpr Always Clean.\u{2028}Line 3.\u{2028}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn paragraph_separator_line_endings_handled() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "Line 1.\u{2029}Line 2 EvalExpr Always Clean.\u{2029}Line 3.\u{2029}Finished(SlotValue, Taint) is emitted.",
        &["line 2: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn u001f_is_not_a_splitlines_separator() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "Line 1.\u{1f}Line 2 EvalExpr Always Clean.\u{1f}Line 3.\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    ensure!(
        stderr.contains("line 1: EvalExpr stale taint wording: Always Clean"),
        "U+001F is not a splitlines separator; finding should be on line 1. Got:\n{}",
        stderr
    )?;

    Ok(())
}

#[test]
fn crlf_counts_as_one_line_ending() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "Line 1.\r\nLine 2.\r\nLine 3.\r\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    try_assert_eq!(result.status.code(), Some(0))?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "doc taint consistency: PASS\n")?;

    Ok(())
}

#[test]
fn consecutive_separators_produce_empty_lines()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "Line 1.\n\nLine 3.\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    try_assert_eq!(result.status.code(), Some(0))?;

    Ok(())
}

#[test]
fn trailing_separator_adds_no_spurious_line() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let doc = "Line 1.\nLine 2.\n";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    ensure!(
        stderr.contains("missing finish signal taint wording"),
        "Expected missing finish wording error. Got:\n{}",
        stderr
    )?;

    Ok(())
}

#[test]
fn finding_on_line_one() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr Always Clean.\nFinished(SlotValue, Taint) is emitted.",
        &["line 1: EvalExpr stale taint wording: Always Clean"],
    )?;

    Ok(())
}

#[test]
fn node_findings_preserve_duplicates() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr Always Clean.\nEvalExpr no taint join of expression operands.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "line 1: EvalExpr stale taint wording: Always Clean",
            "line 2: EvalExpr stale taint wording: no taint join of expression operands",
        ],
    )?;

    Ok(())
}

#[test]
fn vocabulary_findings_collected_once() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = "Clean < Secret < DerivedFromSecret and again Clean < Secret < DerivedFromSecret.\nFinished(SlotValue, Taint) is emitted.";
    let path = TestDoc::new(doc)?;
    let result = run_checker(&[path.path_str()?])?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    let count = stderr
        .lines()
        .filter(|l| l.contains("wrong lattice order"))
        .count();
    try_assert_eq!(
        count,
        1,
        "Vocabulary findings collected once per document, not per occurrence. Got {}.",
        count
    )?;

    Ok(())
}

#[test]
fn realistic_document_with_mixed_issues() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success(
        "Velvet Ballistics Taint Model\n\nData-flow taint joins occur in EvalExpr.\nBuildObject joins field taints.\nBuildList joins item taints.\n\nOn finish, emit Finished(SlotValue, Taint).",
    )?;

    Ok(())
}

#[test]
fn realistic_document_with_stale_wording() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Velvet Ballistics Taint Model\n\nEvalExpr produces Always Clean output.\nBuildObject does no join of field taints.\n\nOn finish, emit Finished(SlotValue). Finished(SlotValue, Taint) is emitted.",
        &[
            "line 3: EvalExpr stale taint wording: Always Clean",
            "line 4: BuildObject stale taint wording: no join of field taints",
            "stale finish signal missing taint",
        ],
    )?;

    Ok(())
}

#[test]
fn all_nodes_on_one_line_per_node_ordering() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    assert_failure(
        "EvalExpr Always Clean write_slot not write_slot_with_taint BuildObject Always Clean write_slot not write_slot_with_taint BuildList Always Clean write_slot not write_slot_with_taint.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "line 1: EvalExpr stale taint wording: Always Clean",
            "line 1: EvalExpr stale taint wording: write_slot",
            "line 1: BuildObject stale taint wording: Always Clean",
            "line 1: BuildObject stale taint wording: write_slot",
            "line 1: BuildList stale taint wording: Always Clean",
            "line 1: BuildList stale taint wording: write_slot",
        ],
    )?;

    Ok(())
}

#[test]
fn all_nodes_on_one_line_healthy_baseline() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_success(
        "EvalExpr joins operand taints. BuildObject joins field taints. BuildList joins item taints.\nFinished(SlotValue, Taint) is emitted.",
    )?;

    Ok(())
}

#[test]
fn non_utf8_os_argument_no_panic_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let bytes: Vec<u8> = vec![116, 101, 115, 116, 47, 255, 255, 255, 255, 46, 109, 100];
    let arg = OsString::from_vec(bytes);

    let mut cmd = Command::new(BINARY);
    cmd.arg(arg);
    let result = cmd
        .output()
        .map_err(|error| format!("run checker: {error:?}"))?;
    try_assert_eq!(
        result.status.code(),
        Some(2),
        "non-UTF8 argument must exit 2"
    )?;
    let stdout =
        String::from_utf8(result.stdout).map_err(|error| format!("stdout utf-8: {error:?}"))?;
    try_assert_eq!(stdout, "")?;
    let stderr =
        String::from_utf8(result.stderr).map_err(|error| format!("stderr utf-8: {error:?}"))?;
    ensure!(
        stderr.starts_with("error:"),
        "stderr must start with error: prefix, got: {:?}",
        stderr
    )?;

    Ok(())
}

#[test]
fn all_eval_expr_phrases_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "EvalExpr Always Clean always Clean No taint join no taint join of expression operands.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "line 1: EvalExpr stale taint wording: Always Clean",
            "line 1: EvalExpr stale taint wording: always Clean",
            "line 1: EvalExpr stale taint wording: No taint join",
            "line 1: EvalExpr stale taint wording: no taint join of expression operands",
        ],
    )?;

    Ok(())
}

#[test]
fn all_build_object_phrases_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildObject Always Clean always Clean no join of field taints.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "line 1: BuildObject stale taint wording: Always Clean",
            "line 1: BuildObject stale taint wording: always Clean",
            "line 1: BuildObject stale taint wording: no join of field taints",
        ],
    )?;

    Ok(())
}

#[test]
fn all_build_list_phrases_detected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "BuildList Always Clean always Clean no join of item taints.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "line 1: BuildList stale taint wording: Always Clean",
            "line 1: BuildList stale taint wording: always Clean",
            "line 1: BuildList stale taint wording: no join of item taints",
        ],
    )?;

    Ok(())
}

#[test]
fn stdout_write_failure_to_dev_full_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let doc = TestDoc::new("Finished(SlotValue, Taint) is emitted.")?;
    let mut cmd = Command::new(BINARY);
    cmd.arg(doc.path_str()?);
    let dev_full = fs::File::options()
        .write(true)
        .open("/dev/full")
        .map_err(|error| format!("open writable /dev/full: {error:?}"))?;
    cmd.stdout(dev_full);
    let result = cmd
        .output()
        .map_err(|error| format!("run checker: {error:?}"))?;
    try_assert_eq!(result.status.code(), Some(2), "write failure must exit 2")?;

    Ok(())
}

#[test]
fn multiple_vocabulary_conflicts_all_reported()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "Clean < Secret < DerivedFromSecret Secret downgrades to Clean Private\nFinished(SlotValue, Taint) is emitted.",
        &[
            "wrong lattice order",
            "secret downgrade claim",
            "unknown taint term",
        ],
    )?;

    Ok(())
}

#[test]
fn multiple_control_flow_conflations_all_reported()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    assert_failure(
        "The engine tracks secret branch-condition taint and tracks branch-condition taint.\nFinished(SlotValue, Taint) is emitted.",
        &[
            "control-flow taint conflation: tracks secret branch-condition taint",
            "control-flow taint conflation: tracks branch-condition taint",
        ],
    )?;

    Ok(())
}
