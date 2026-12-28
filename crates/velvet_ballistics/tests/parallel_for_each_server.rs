//! A `for_each` with `at_once` above one, on the real binary: compiled, stored, submitted
//! over the socket, killed between two parallel loops and finished by the next process.
#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

#[path = "support/ipc_process_crash_recovery.rs"]
mod support;

use std::path::Path;
use std::process::Command;
use support::{CrashFixture, TestResult};
use vb_core::{RunId, RuntimePolicy, SlotValue, StepIdx, WorkflowDigest};
use vb_ipc::server::IpcResponse;
use vb_ipc::{IpcCommand, IpcPayload, SubmitRunPayload};
use vb_storage::{FjallJournal, JournalEvent};

const TWO_LOOPS: &str = "version: velvet-ballistics/v1
name: parallel_sums
when: {manual: {}}
vars: {xs: [3, 5, 7, 11]}
steps:
  - id: first
    for_each:
      input: '$vars.xs'
      variable: entry
      at_once: 2
      steps:
        - id: double
          set: {output: doubled, value: '$entry * 2'}
  - id: subtotal
    set: {output: subtotal, value: 'sum($step.first)'}
  - id: hold
    ask: {prompt: '$subtotal'}
  - id: second
    for_each:
      input: '$vars.xs'
      variable: again
      at_once: 3
      steps:
        - id: add
          set: {output: added, value: '$again + $step.subtotal'}
  - id: total
    set: {output: total, value: 'sum($step.second)'}
  - id: done
    finish: {result: total}
";

const ONE_LOOP: &str = "version: velvet-ballistics/v1
name: parallel_sums
when: {manual: {}}
vars: {xs: [3, 5, 7, 11]}
steps:
  - id: first
    for_each:
      input: '$vars.xs'
      variable: entry
      at_once: 2
      steps:
        - id: double
          set: {output: doubled, value: '$entry * 2'}
  - id: total
    set: {output: total, value: 'sum($step.first)'}
  - id: done
    finish: {result: total}
";

fn store(path: &Path) -> TestResult<WorkflowDigest> {
    let workflow = vb_compile::compile_workflow(TWO_LOOPS.as_bytes())?;
    check_condition!(workflow.concurrent_requirements().is_some());
    let journal = FjallJournal::open(path, None)?;
    vb_storage::submit_artifact(&journal, &workflow, RuntimePolicy::Strict)?;
    Ok(workflow.digest())
}

fn pending_ask(
    fixture: &mut CrashFixture,
    run: RunId,
    correlation: u64,
) -> TestResult<(StepIdx, u64)> {
    let query = postcard::to_allocvec(&IpcPayload::InspectPendingAsk { run_id: run })?;
    for poll in 0..20 {
        let correlation = correlation
            .checked_add(poll)
            .ok_or("correlation overflow")?;
        if let IpcResponse::PendingAsk {
            ask_step,
            boundary_seq,
            ..
        } = fixture.request(IpcCommand::InspectPendingAsk, correlation, &query)?
        {
            return Ok((ask_step, boundary_seq));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("the run did not reach its question".into())
}

fn result(events: &[JournalEvent]) -> TestResult<SlotValue> {
    let slot = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::RunFinished { result, .. } => Some(*result),
            _ => None,
        })
        .ok_or("the run did not finish")?;
    let bytes = events
        .iter()
        .rev()
        .find_map(|event| match event {
            JournalEvent::SlotWrittenEvent {
                slot: written,
                value,
                ..
            } if *written == slot => value.as_deref(),
            _ => None,
        })
        .ok_or("the result was not written")?;
    Ok(postcard::from_bytes(bytes)?)
}

fn started(events: &[JournalEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, JournalEvent::StepStarted { .. }))
        .count()
}

#[test]
fn parallel_loops_run_over_the_socket_and_survive_a_kill_between_them() -> TestResult {
    let mut fixture = CrashFixture::new()?;
    let run = RunId::new(86_070);
    let workflow = store(fixture.db_path())?;
    fixture.start_server("first.sock")?;
    let submit = postcard::to_allocvec(&IpcPayload::SubmitRun(SubmitRunPayload {
        run_id: run,
        workflow,
        input: Vec::new(),
    }))?;
    check_assert_eq!(
        fixture.request(IpcCommand::SubmitRun, 100, &submit)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    let (step, boundary_seq) = pending_ask(&mut fixture, run, 200)?;
    fixture.kill_and_reap()?;
    fixture.copy_after_exit()?;

    fixture.start_server("second.sock")?;
    check_assert_eq!(pending_ask(&mut fixture, run, 300)?, (step, boundary_seq));
    let answer = postcard::to_allocvec(&IpcPayload::AnswerAskBound {
        run_id: run,
        ticket: u64::from(step.get()),
        boundary_seq,
        answer: postcard::to_allocvec(&SlotValue::I64(1))?,
        taint: Some(vb_core::Taint::Clean),
    })?;
    check_assert_eq!(
        fixture.request(IpcCommand::AnswerAsk, 400, &answer)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    std::thread::sleep(std::time::Duration::from_millis(500));
    check_assert_eq!(
        fixture.request(IpcCommand::Shutdown, 500, &[])?,
        IpcResponse::ShuttingDown
    );
    check_condition!(fixture.wait_for_exit()?.success());
    let crashed = fixture.inspect_copy(|journal| Ok(journal.events_for_run_full(run)?))?;
    fixture.delete_copy()?;
    fixture.copy_after_exit()?;
    let finished = fixture.inspect_copy(|journal| Ok(journal.events_for_run_full(run)?))?;
    fixture.delete_copy()?;
    check_condition!(finished.starts_with(&crashed));
    check_condition!(result(&crashed).is_err());
    check_condition!(started(&finished) > started(&crashed));
    // The first loop gives (3 + 5 + 7 + 11) * 2 = 52, the second 26 + 4 * 52.
    check_assert_eq!(result(&finished)?, SlotValue::I64(234));
    fixture.finish()
}

#[test]
fn run_compiled_runs_a_parallel_loop() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (source, compiled, input) = (
        dir.path().join("workflow.yaml"),
        dir.path().join("workflow.vbir"),
        dir.path().join("input.bin"),
    );
    std::fs::write(&source, ONE_LOOP)?;
    std::fs::write(&input, [])?;
    let vb = |args: &[&std::ffi::OsStr]| -> TestResult<String> {
        let output = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
            .args(args)
            .output()?;
        if output.status.success() {
            return Ok(String::from_utf8(output.stdout)?);
        }
        Err(format!("{args:?}: {}", String::from_utf8_lossy(&output.stderr)).into())
    };
    vb(&[
        "compile".as_ref(),
        source.as_ref(),
        "--emit".as_ref(),
        "postcard".as_ref(),
        "--out".as_ref(),
        compiled.as_ref(),
    ])?;
    let printed = vb(&[
        "run-compiled".as_ref(),
        compiled.as_ref(),
        "--input-bin".as_ref(),
        input.as_ref(),
        "--durability".as_ref(),
        "strict".as_ref(),
        "--db".as_ref(),
        dir.path().join("compiled.db").as_ref(),
    ])?;
    let expected = vb(&[
        "run".as_ref(),
        source.as_ref(),
        "--input-bin".as_ref(),
        input.as_ref(),
        "--durability".as_ref(),
        "strict".as_ref(),
        "--db".as_ref(),
        dir.path().join("source.db").as_ref(),
    ])?;
    check_assert_eq!(printed, expected);
    for name in ["compiled.db", "source.db"] {
        let journal = FjallJournal::open(&dir.path().join(name), None)?;
        let events = journal.events_for_run_full(RunId::new(1))?;
        check_assert_eq!(result(&events)?, SlotValue::I64(52));
    }
    Ok(())
}
