use std::{fs, io};

use crate::{
    ast::Span,
    cli::{args::Command, exit::Exit, phases::Failure},
    diag::{Code, Finding},
};

use super::{
    super::{
        counts::GraphCounts,
        phases::{Outcome, Phases},
    },
    run_with,
};

struct Fake(Result<Outcome, Failure>);

impl Phases for Fake {
    fn execute(
        &mut self,
        _command: &Command,
        _source: &[u8],
        _contract: &[u8],
    ) -> Result<Outcome, Failure> {
        self.0.clone()
    }
}

fn strings(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn invoke(text: &str, result: Result<Outcome, Failure>) -> (u8, Vec<u8>, Vec<u8>) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with(&strings(text), &mut Fake(result), &mut stdout, &mut stderr);
    (code, stdout, stderr)
}

fn outcome(stdout: &[u8], artifact: Option<&[u8]>, graphs: Option<&[GraphCounts]>) -> Outcome {
    Outcome {
        stdout: stdout.to_vec(),
        artifact: artifact.map(<[u8]>::to_vec),
        counts: graphs.map(<[GraphCounts]>::to_vec),
    }
}

fn failure(exit: Exit, findings: &[Finding], graphs: Option<&[GraphCounts]>) -> Failure {
    Failure {
        exit,
        findings: findings.to_vec(),
        counts: graphs.map(<[GraphCounts]>::to_vec),
    }
}

fn finding() -> Finding {
    Finding::new(Code::Syntax, Span { line: 1, column: 1 })
}

fn counts() -> [GraphCounts; 1] {
    [GraphCounts {
        graph: "main".to_owned(),
        states: 3,
        requires: 1,
        ensures: 1,
        expect: 0,
        assert: 2,
    }]
}

#[test]
fn wrong_command_lines_exit_two_without_stdout() {
    for text in ["", "fmt", "check a.vl", "explain E_SIZE extra"] {
        let (code, stdout, stderr) = invoke(text, Ok(outcome(&[], None, None)));
        assert_eq!(code, 2);
        assert!(stdout.is_empty());
        assert!(String::from_utf8(stderr).is_ok_and(|text| text.starts_with("usage:")));
    }
}

#[test]
fn accepted_refused_input_and_no_verdict_have_distinct_process_results() {
    let cases = [
        (Ok(outcome(b"done\n", None, None)), 0),
        (Err(failure(Exit::Refused, &[finding()], None)), 1),
        (Err(Failure::input()), 3),
        (Err(Failure::no_verdict()), 4),
    ];
    for (result, expected) in cases {
        let (code, _, _) = invoke("explain E_SYNTAX", result);
        assert_eq!(code, expected);
    }
}

#[test]
fn missing_input_exits_three_without_calling_a_phase() {
    assert!(check_missing_input().is_ok_and(|passed| passed));
}

fn check_missing_input() -> io::Result<bool> {
    let directory = tempfile::tempdir()?;
    let missing = directory.path().join("missing.vl");
    let args = vec!["fmt".to_owned(), missing.to_string_lossy().into_owned()];
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with(
        &args,
        &mut Fake(Ok(outcome(b"wrong", None, None))),
        &mut stdout,
        &mut stderr,
    );
    Ok(code == 3 && stdout.is_empty())
}

#[test]
fn check_counts_follow_findings_on_refusal_and_success() {
    assert!(check_counts_order().is_ok_and(|passed| passed));
}

fn check_counts_order() -> io::Result<bool> {
    let (code, stdout, stderr) = invoke(
        "check missing.vl --contract contract.json",
        Ok(outcome(&[], None, None)),
    );
    let mut passed = code == 3 && stdout.is_empty() && !stderr.is_empty();

    let directory = tempfile::tempdir()?;
    let source = directory.path().join("input.vl");
    let contract = directory.path().join("contract.json");
    fs::write(&source, b"source")?;
    fs::write(&contract, b"contract")?;
    let args = vec![
        "check".to_owned(),
        source.to_string_lossy().into_owned(),
        "--contract".to_owned(),
        contract.to_string_lossy().into_owned(),
    ];
    let cases = [
        (
            Ok(outcome(b"finding\n", None, Some(&counts()))),
            0,
            "finding\n{\"counts\":[{\"graph\":\"main\",\"states\":3,\"requires\":1,\"ensures\":1,\"expect\":0,\"assert\":2}]}\n",
        ),
        (
            Err(failure(Exit::Refused, &[finding()], Some(&counts()))),
            1,
            "{\"edition\":\"1.6\",\"code\":\"E_SYNTAX\",\"at\":\"-\",\"line\":1,\"column\":1,\"field\":\"-\",\"rule\":\"-\",\"need\":\"-\",\"fix\":\"correct\"}\n{\"counts\":[{\"graph\":\"main\",\"states\":3,\"requires\":1,\"ensures\":1,\"expect\":0,\"assert\":2}]}\n",
        ),
    ];
    for (result, expected_code, expected_stdout) in cases {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with(&args, &mut Fake(result), &mut stdout, &mut stderr);
        passed &=
            code == expected_code && stdout == expected_stdout.as_bytes() && stderr.is_empty();
    }
    Ok(passed)
}

#[test]
fn build_without_an_artifact_does_not_replace_an_existing_file() {
    assert!(check_missing_artifact().is_ok_and(|passed| passed));
}

fn check_missing_artifact() -> io::Result<bool> {
    let directory = tempfile::tempdir()?;
    let (args, artifact) = build_args(directory.path())?;
    fs::write(&artifact, b"old")?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with(
        &args,
        &mut Fake(Ok(outcome(&[], None, Some(&counts())))),
        &mut stdout,
        &mut stderr,
    );
    Ok(code == 4 && stdout.is_empty() && fs::read(artifact)? == b"old")
}

#[test]
fn failed_build_leaves_an_existing_artifact_untouched() {
    assert!(check_failed_build().is_ok_and(|passed| passed));
}

fn check_failed_build() -> io::Result<bool> {
    let directory = tempfile::tempdir()?;
    let (args, artifact) = build_args(directory.path())?;
    fs::write(&artifact, b"old")?;
    let mut passed = true;
    for result in [
        Err(failure(Exit::Refused, &[finding()], None)),
        Err(Failure::input()),
        Err(Failure::no_verdict()),
    ] {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        passed &= run_with(&args, &mut Fake(result), &mut stdout, &mut stderr) != 0;
        passed &= fs::read(&artifact)? == b"old";
    }
    Ok(passed)
}

#[test]
fn successful_build_replaces_the_artifact_before_reporting_success() {
    assert!(check_successful_build().is_ok_and(|passed| passed));
}

fn check_successful_build() -> io::Result<bool> {
    let directory = tempfile::tempdir()?;
    let (args, artifact) = build_args(directory.path())?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with(
        &args,
        &mut Fake(Ok(outcome(
            b"finding\n",
            Some(b"artifact"),
            Some(&counts()),
        ))),
        &mut stdout,
        &mut stderr,
    );
    Ok(code == 0
        && fs::read(artifact)? == b"artifact"
        && stdout
            == b"finding\n{\"counts\":[{\"graph\":\"main\",\"states\":3,\"requires\":1,\"ensures\":1,\"expect\":0,\"assert\":2}]}\n")
}

#[test]
fn disconnected_production_phase_fails_closed() {
    let (code, stdout, stderr) = invoke("explain E_SYNTAX", Err(Failure::no_verdict()));
    assert_eq!(code, 4);
    assert!(stdout.is_empty());
    assert!(String::from_utf8(stderr).is_ok_and(|text| text.contains("no verdict")));
}

fn build_args(directory: &std::path::Path) -> io::Result<(Vec<String>, std::path::PathBuf)> {
    let source = directory.join("source.vl");
    let contract = directory.join("contract.json");
    let artifact = directory.join("artifact");
    fs::write(&source, b"source")?;
    fs::write(&contract, b"contract")?;
    Ok((
        vec![
            "build".to_owned(),
            source.to_string_lossy().into_owned(),
            "--contract".to_owned(),
            contract.to_string_lossy().into_owned(),
            "--out".to_owned(),
            artifact.to_string_lossy().into_owned(),
        ],
        artifact,
    ))
}
