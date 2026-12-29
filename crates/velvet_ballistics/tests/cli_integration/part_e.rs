include!("part_e_support.rs");

#[test]
fn public_incident_cli_reports_abandonment_as_unknown_in_all_formats()
-> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{ActionId, ActionTicket, action::compute_step_action_key, ids::SeqNo};
    use vb_storage::EventSeq;
    let dir = cli_tempdir()?;
    let run = RunId::new(42);
    let action = ActionId::new(9);
    let seq = SeqNo::new(1);
    let ticket = ActionTicket {
        run,
        action,
        step: StepIdx::new(5),
        seq,
        attempt: 1,
        run_attempt: 1,
        idempotency_key: compute_step_action_key(run, 1, StepIdx::new(5), seq, action),
        capacity: 1,
        fencing_token: 1,
    };
    let advice = "check the external system for abandoned actions before retry or compensation";
    for (code, terminal) in [
        (
            "RunCancelled",
            JournalEvent::RunCancelled {
                run,
                seq: EventSeq::new(3),
                attempt: 1,
                reason: None,
            },
        ),
        (
            "RunKilled",
            JournalEvent::RunKilled {
                run,
                seq: EventSeq::new(3),
                attempt: 1,
            },
        ),
    ] {
        let db = dir.path().join(code);
        let rows = [
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::ZERO,
                step: ticket.step,
                attempt: 1,
            },
            JournalEvent::ActionScheduledTicket {
                run,
                seq: EventSeq::new(1),
                ticket,
                input: SlotIdx::ZERO,
                output: SlotIdx::new(1),
                action_abi_digest: WorkflowDigest::from_bytes([1; 32]),
            },
            JournalEvent::ActionAbandoned {
                run,
                seq: EventSeq::new(2),
                ticket,
            },
            terminal,
        ];
        {
            let journal = FjallJournal::open(&db, None)?;
            journal.append_strict_batch(&rows)?;
            journal.put_snapshot(&vb_storage::RunSnapshot {
                run,
                seq: EventSeq::new(3),
                workflow: WorkflowDigest::from_bytes([2; 32]),
                slots: Vec::new(),
                taint: Vec::new(),
            })?;
        }
        for format in ["text", "yaml", "postcard"] {
            let output = run_cli(&[
                "incident".as_ref(),
                "42".as_ref(),
                "--db".as_ref(),
                db.as_os_str(),
                "--emit".as_ref(),
                format.as_ref(),
            ])
            .ok_or("incident did not run")?;
            assert_cli_success(&output, "incident");
            if format == "text" {
                let text = output_stdout(&output);
                check_condition!(text.contains("step=5 action=9 certainty=unknown"));
                check_condition!(text.contains(advice));
                check_condition!(!text.contains("completed side effects"));
            } else {
                let report = if format == "yaml" {
                    parse_yaml_stdout(&output, "incident")?
                } else {
                    cli_postcard::decode_postcard_json(&output.stdout)?.1
                };
                check_assert_eq!(
                    report
                        .get("failure_code")
                        .and_then(serde_json::Value::as_str),
                    Some(code)
                );
                check_assert_eq!(
                    report.get("side_effects"),
                    Some(&serde_json::json!([{"step":5,"action":9,"certainty":"unknown"}]))
                );
                let hints = report
                    .get("repair_hints")
                    .and_then(serde_json::Value::as_array)
                    .ok_or("missing repair hints")?;
                check_assert_eq!(
                    hints.first().and_then(serde_json::Value::as_str),
                    Some(advice)
                );
                check_condition!(!hints.iter().any(|hint| {
                    hint.as_str()
                        .is_some_and(|s| s.contains("completed side effects"))
                }));
            }
        }
        check_assert_eq!(
            FjallJournal::open(&db, None)?.events_for_run_full(run)?,
            rows
        );
    }
    Ok(())
}

#[test]
fn public_cancel_cli_distinguishes_no_ops_from_the_single_durable_cancellation()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let db = dir.path().join("cancel.db");
    let run = RunId::new(17);
    let accepted = JournalEvent::RunAccepted {
        run,
        seq: vb_storage::EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([42; 32]),
    };
    FjallJournal::open(&db, None)?.append_journaled(&accepted)?;
    let mut expected = vec![accepted];
    for (id, status, detail, resume) in [
        (
            "18",
            "idempotent_no_op",
            "not found (idempotent no-op)",
            false,
        ),
        ("17", "cancelled", "cancelled", false),
        (
            "17",
            "already_terminal",
            "already terminal (idempotent no-op)",
            false,
        ),
        (
            "17",
            "already_terminal",
            "already terminal (idempotent no-op)",
            true,
        ),
        (
            "17",
            "already_terminal",
            "already terminal (idempotent no-op)",
            false,
        ),
    ] {
        if resume {
            let journal = FjallJournal::open(&db, None)?;
            let timestamp = vb_core::UtcTimestamp::from_timestamp(100, 0).ok_or("clock")?;
            check_condition!(
                velvet_ballistics::lifecycle::resume_with_clock(run, &journal, || timestamp)
                    .is_err(),
                "resume of a cancelled run must be refused"
            );
        }
        let output = run_cli(&[
            "cancel".as_ref(),
            id.as_ref(),
            "--db".as_ref(),
            db.as_os_str(),
            "--reason".as_ref(),
            "stop".as_ref(),
            "--emit".as_ref(),
            "yaml".as_ref(),
        ])
        .ok_or("cancel did not run")?;
        check_assert_eq!(output.status.code(), Some(0));
        let reply = serde_saphyr::from_str::<serde_json::Value>(&output_stdout(&output))?;
        check_assert_eq!(
            reply,
            serde_json::json!({
                "success": true, "run_id": id, "status": status, "detail": detail, "reason": "stop",
            })
        );
        if status == "cancelled" {
            expected.push(JournalEvent::RunCancelled {
                run,
                seq: vb_storage::EventSeq::new(1),
                attempt: 1,
                reason: Some("stop".into()),
            });
        }
        let journal = FjallJournal::open(&db, None)?;
        check_assert_eq!(journal.events_for_run_full(run)?, expected);
        check_condition!(journal.events_for_run_full(RunId::new(18))?.is_empty());
        journal.put_snapshot(&vb_storage::RunSnapshot {
            run,
            seq: expected.last().ok_or("missing run history")?.seq(),
            workflow: WorkflowDigest::from_bytes([42; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        })?;
        check_condition!(journal.events_for_run(run)?.is_empty());
    }
    Ok(())
}

#[test]
fn public_kill_cli_is_restart_safe_across_suspended_and_terminal_states()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = WorkflowDigest::from_bytes([43; 32]);
    let cases = [
        ("active", vec![], true),
        (
            "ask-suspended",
            vec![JournalEvent::AskScheduledEvent {
                run: RunId::new(18),
                seq: vb_storage::EventSeq::new(1),
                step: StepIdx::new(3),
                attempt: 1,
            }],
            true,
        ),
        (
            "wait-suspended",
            vec![JournalEvent::WaitScheduledEvent {
                run: RunId::new(18),
                seq: vb_storage::EventSeq::new(1),
                step: StepIdx::new(4),
                attempt: 1,
            }],
            true,
        ),
        (
            "finished",
            vec![JournalEvent::RunFinished {
                run: RunId::new(18),
                seq: vb_storage::EventSeq::new(1),
                result: SlotIdx::ZERO,
                attempt: 1,
            }],
            false,
        ),
    ];

    for (name, suffix, killable) in cases {
        let db = dir.path().join(format!("kill-{name}.db"));
        let run = RunId::new(18);
        let accepted = JournalEvent::RunAccepted {
            run,
            seq: vb_storage::EventSeq::ZERO,
            workflow,
        };
        let mut expected = vec![accepted.clone()];
        let suffix = suffix
            .into_iter()
            .map(|event| match event {
                JournalEvent::AskScheduledEvent {
                    seq, step, attempt, ..
                } => JournalEvent::AskScheduledEvent {
                    run,
                    seq,
                    step,
                    attempt,
                },
                JournalEvent::WaitScheduledEvent {
                    seq, step, attempt, ..
                } => JournalEvent::WaitScheduledEvent {
                    run,
                    seq,
                    step,
                    attempt,
                },
                JournalEvent::RunFinished {
                    seq,
                    result,
                    attempt,
                    ..
                } => JournalEvent::RunFinished {
                    run,
                    seq,
                    result,
                    attempt,
                },
                _ => unreachable!("kill fixture must contain one lifecycle suffix"),
            })
            .collect::<Vec<_>>();
        expected.extend(suffix);
        FjallJournal::open(&db, None)?.append_strict_batch(&expected)?;

        let outcomes = if killable {
            [
                ("killed", "killed"),
                ("already_terminal", "already terminal (idempotent no-op)"),
            ]
        } else {
            [
                ("already_terminal", "already terminal (idempotent no-op)"),
                ("already_terminal", "already terminal (idempotent no-op)"),
            ]
        };
        for (status, detail) in outcomes {
            let output = run_cli(&[
                "kill".as_ref(),
                "18".as_ref(),
                "--db".as_ref(),
                db.as_os_str(),
                "--emit".as_ref(),
                "yaml".as_ref(),
            ])
            .ok_or("kill did not run")?;
            check_assert_eq!(output.status.code(), Some(0));
            let reply = serde_saphyr::from_str::<serde_json::Value>(&output_stdout(&output))?;
            check_assert_eq!(
                reply,
                serde_json::json!({
                    "success": true,
                    "run_id": "18",
                    "status": status,
                    "detail": detail,
                })
            );
            let journal = FjallJournal::open(&db, None)?;
            if status == "killed" {
                expected.push(JournalEvent::RunKilled {
                    run,
                    seq: vb_storage::EventSeq::new(
                        u64::try_from(expected.len()).map_err(|_| "event count overflow")?,
                    ),
                    attempt: 1,
                });
            }
            check_assert_eq!(journal.events_for_run_full(run)?, expected);
        }
    }
    Ok(())
}

#[test]
fn public_answer_cli_rejects_acknowledgments_for_other_requests()
-> Result<(), Box<dyn std::error::Error>> {
    use std::io::{ErrorKind, Write};
    use std::os::unix::net::UnixListener;
    use vb_ipc::{IpcCommand, server::IpcResponse};

    let dir = tempfile::Builder::new().prefix("vb-").tempdir()?;
    let db = dir.path().join("answer.db");
    let value = dir.path().join("value");
    std::fs::write(&value, postcard::to_allocvec(&SlotValue::I64(42))?)?;
    let listener = UnixListener::bind(db.with_extension("sock"))?;
    listener.set_nonblocking(true)?;
    for (command, correlation, run_id) in [
        (IpcCommand::AnswerAsk, 0, 18),
        (IpcCommand::AnswerAsk, 1, 17),
        (IpcCommand::Health, 0, 17),
    ] {
        let mut child = ProcessCommand::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
            .args([
                "answer",
                "17",
                "--slot",
                "1",
                "--boundary-seq",
                "3",
                "--value",
            ])
            .arg(&value)
            .arg("--db")
            .arg(&db)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        for _ in 0..400 {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
                    let header = vb_ipc::read_frame_header(&mut stream)?;
                    let payload = vb_ipc::read_frame_payload(&mut stream, &header)?;
                    check_assert_eq!(
                        (header.command, header.correlation),
                        (IpcCommand::AnswerAsk, 0)
                    );
                    check_condition!(matches!(
                        postcard::from_bytes::<vb_ipc::IpcPayload>(&payload)?,
                        vb_ipc::IpcPayload::AnswerAskBound { run_id, .. } if run_id == RunId::new(17)
                    ));
                    let reply = postcard::to_allocvec(&IpcResponse::AcceptedRun { run_id })?;
                    stream.write_all(&vb_ipc::encode_frame(command, 0, correlation, &reply)?)?;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    if child.try_wait()?.is_some() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => return Err(error.into()),
            }
        }
        if child.try_wait()?.is_none() {
            child.kill()?;
            child.wait()?;
            return Err("answer CLI did not exit".into());
        }
        let output = child.wait_with_output()?;
        check_assert_eq!(output.status.code(), Some(1));
        check_condition!(output.stdout.is_empty());
        check_condition!(output_stderr(&output).contains("unexpected response: AcceptedRun"));
    }
    Ok(())
}

fn run_answer_cli(
    fixture: &mut AnswerCliFixture,
    selector_flag: &str,
    selector: (u16, Option<u64>),
    value_flag: &str,
    value: SlotValue,
    format: Option<&str>,
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let value_file = fixture._directory.path().join("answer.postcard");
    std::fs::write(&value_file, postcard::to_allocvec(&value)?)?;
    let child = answer_process(
        fixture,
        selector_flag,
        selector,
        value_flag,
        &value_file,
        format,
    )?;
    poll_cli(fixture, child)
}

fn poll_cli(
    fixture: &mut AnswerCliFixture,
    mut child: std::process::Child,
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    for _ in 0..64 {
        fixture
            .server
            .poll_once(&mut fixture.runtime, Some(Duration::from_millis(5)))?;
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
    }
    child.kill()?;
    let _output = child.wait_with_output()?;
    Err(std::io::Error::other("Ask CLI did not finish within 64 polls").into())
}

fn answer_process(
    fixture: &AnswerCliFixture,
    selector_flag: &str,
    (selector, boundary_seq): (u16, Option<u64>),
    value_flag: &str,
    value_file: &std::path::Path,
    format: Option<&str>,
) -> Result<std::process::Child, std::io::Error> {
    let _guard = journal_guard::acquire()?;
    let mut command = ProcessCommand::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
    command.args(["answer", &fixture.run.get().to_string(), selector_flag]);
    command
        .arg(selector.to_string())
        .arg(value_flag)
        .arg(value_file);
    if let Some(seq) = boundary_seq {
        command.arg("--boundary-seq").arg(seq.to_string());
    }
    command.arg("--db").arg(&fixture.db);
    if let Some(format) = format {
        command.args(["--emit", format]);
    }
    command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AnswerObservation {
    state: vb_runtime::shard::types::RunState,
    ticket: Option<AskTicket>,
    events: Vec<JournalEvent>,
    trace: Vec<TraceEvent>,
    counters: vb_runtime::counters::CounterSnapshot,
    queue_depth: usize,
}

fn observe_answer(
    fixture: &AnswerCliFixture,
    step: StepIdx,
) -> Result<AnswerObservation, Box<dyn std::error::Error>> {
    Ok(AnswerObservation {
        state: fixture.runtime.inspect_run_state(fixture.run)?.clone(),
        ticket: fixture.runtime.lookup_pending_ask_ticket(fixture.run, step),
        events: fixture.journal.events_for_run_full(fixture.run)?,
        trace: fixture.runtime.list_events(fixture.run)?,
        counters: fixture.runtime.counters_snapshot(),
        queue_depth: fixture
            .runtime
            .pending_boundary_snapshot(64)
            .command_queue_depth(),
    })
}

fn assert_answer_refusal_read_only(
    fixture: &mut AnswerCliFixture,
    ticket: AskTicket,
    selector: u16,
    boundary_seq: u64,
    format: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let before = observe_answer(fixture, ticket.ask_step())?;
    let output = run_answer_cli(
        fixture,
        "--slot",
        (selector, Some(boundary_seq)),
        "--value",
        SlotValue::I64(5),
        format,
    )?;
    assert_cli_refusal(&output, format)?;
    fixture.runtime.tick_all()?;
    check_assert_eq!(observe_answer(fixture, ticket.ask_step())?, before);
    Ok(())
}

fn assert_legacy_answer_refusal_read_only(
    fixture: &mut AnswerCliFixture,
    ticket: AskTicket,
    format: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let before = observe_answer(fixture, ticket.ask_step())?;
    let step = ticket.ask_step().get();
    let slot = ticket.answer_slot().get();
    let seq = Some(ticket.boundary_seq().get());
    for (selector, binding, value, rejected) in [
        ("--step", (step, None), "--value-file", "--step"),
        ("--step", (step, seq), "--value", "--step"),
        ("--slot", (slot, seq), "--value-file", "--value-file"),
    ] {
        let output = run_answer_cli(fixture, selector, binding, value, SlotValue::I64(5), format)?;
        assert_legacy_answer_error(&output, rejected, format)?;
        fixture.runtime.tick_all()?;
        check_assert_eq!(observe_answer(fixture, ticket.ask_step())?, before);
    }
    Ok(())
}

fn assert_legacy_answer_error(
    output: &std::process::Output,
    rejected: &str,
    format: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    check_assert_eq!(output.status.code(), Some(2));
    check_assert_eq!(output_stdout(output), "");
    let message = format!("unknown flag for answer: {rejected}");
    let report: serde_json::Value = match format {
        None => {
            let stderr = output_stderr(output);
            check_condition!(stderr.starts_with(&format!("{message}\n\n")), "{stderr}");
            check_condition!(stderr.contains(
                "answer     <run_id> --slot <N> --boundary-seq <N> --value <file> --db <path>"
            ));
            return Ok(());
        }
        Some("yaml") => serde_saphyr::from_str(&output_stderr(output))?,
        Some("postcard") => cli_postcard::decode_postcard_json(&output.stderr)?.1,
        Some(other) => return Err(format!("unexpected output format: {other}").into()),
    };
    check_assert_eq!(
        report,
        serde_json::json!({
            "schema_version": "velvet-ballistics/cli-output/v1",
            "kind": "DiagnosticReport",
            "exit_code": 2,
            "message": message,
        })
    );
    Ok(())
}

fn inspect_ask_cli(
    fixture: &mut AnswerCliFixture,
    ticket: AskTicket,
) -> Result<(u16, u64), Box<dyn std::error::Error>> {
    let _guard = journal_guard::acquire()?;
    let child = ProcessCommand::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args([
            "inspect-pending-ask",
            &fixture.run.get().to_string(),
            "--emit",
            "yaml",
            "--db",
        ])
        .arg(&fixture.db)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let output = poll_cli(fixture, child)?;
    check_assert_eq!(output.status.code(), Some(0));
    check_assert_eq!(output_stderr(&output), "");
    #[derive(serde::Deserialize)]
    struct PendingAsk {
        success: bool,
        run_id: u64,
        ask_step: u16,
        answer_slot: u16,
        boundary_seq: u64,
    }
    let response: PendingAsk = serde_saphyr::from_str(&output_stdout(&output))?;
    check_condition!(response.success);
    check_assert_eq!(
        (
            response.run_id,
            response.ask_step,
            response.answer_slot,
            response.boundary_seq
        ),
        (
            fixture.run.get(),
            ticket.ask_step().get(),
            ticket.answer_slot().get(),
            ticket.boundary_seq().get()
        )
    );
    Ok((response.answer_slot, response.boundary_seq))
}

fn assert_cli_refusal(
    output: &std::process::Output,
    format: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    check_assert_eq!(output.status.code(), Some(1));
    check_assert_eq!(output_stdout(output), "");
    let expected =
        serde_json::json!({"success": false, "error": "unexpected response: BadRequest"});
    match format {
        None => check_assert_eq!(output_stderr(output), "unexpected response: BadRequest\n"),
        Some("yaml") => check_assert_eq!(
            serde_saphyr::from_str::<serde_json::Value>(&output_stderr(output))?,
            expected
        ),
        Some("postcard") => check_assert_eq!(
            cli_postcard::decode_postcard_json(&output.stderr)?.1,
            expected
        ),
        Some(other) => return Err(format!("unexpected output format: {other}").into()),
    }
    Ok(())
}

fn assert_cli_answer(
    output: &std::process::Output,
    run: RunId,
    format: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    check_assert_eq!(output.status.code(), Some(0));
    check_assert_eq!(output_stderr(output), "");
    match format {
        None => check_assert_eq!(
            output_stdout(output),
            format!("answer accepted for run {}\n", run.get())
        ),
        Some("yaml") => check_assert_eq!(
            serde_saphyr::from_str::<serde_json::Value>(&output_stdout(output))?,
            answer_success(run)
        ),
        Some("postcard") => check_assert_eq!(
            cli_postcard::decode_postcard_json(&output.stdout)?.1,
            answer_success(run)
        ),
        Some(other) => return Err(format!("unexpected output format: {other}").into()),
    }
    Ok(())
}

fn answer_success(run: RunId) -> serde_json::Value {
    serde_json::json!({"success": true, "run_id": run.get()})
}

fn assert_answer_write(
    events: &[JournalEvent],
    slot: SlotIdx,
    value: SlotValue,
) -> Result<(), Box<dyn std::error::Error>> {
    let writes = events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::SlotWrittenEvent {
                slot: actual,
                value: Some(bytes),
                extra: Some(extra),
                ..
            } if *actual == slot => Some((bytes, extra)),
            _ => None,
        })
        .collect::<Vec<_>>();
    check_condition!(
        !writes.is_empty(),
        "slot {slot:?} has no retained answer write"
    );
    for (bytes, extra) in writes {
        check_assert_eq!(postcard::from_bytes::<SlotValue>(bytes)?, value);
        let taint = match decode_slot_written_extra(extra).map_err(|error| format!("{error:?}"))? {
            DecodedSlotWrittenExtra::Envelope(envelope) => envelope.taint,
            DecodedSlotWrittenExtra::LegacyFrameExtra(_) => {
                return Err("answer write lacks taint envelope".into());
            }
        };
        check_assert_eq!(taint, Taint::Clean);
    }
    Ok(())
}

fn assert_answer_effects(fixture: &AnswerCliFixture) -> Result<(), Box<dyn std::error::Error>> {
    let events = fixture.journal.events_for_run_full(fixture.run)?;
    assert_answer_write(&events, SlotIdx::new(1), SlotValue::I64(99))?;
    assert_answer_write(&events, SlotIdx::new(2), SlotValue::I64(101))?;
    assert_answer_write(&events, SlotIdx::new(3), SlotValue::I64(103))?;
    let answered = events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::AskAnsweredEvent { run, step, .. } if *run == fixture.run => Some(*step),
            _ => None,
        })
        .collect::<Vec<_>>();
    check_assert_eq!(answered, fixture.asks);
    let trace = fixture.runtime.list_events(fixture.run)?;
    let answered_slots = trace
        .iter()
        .filter_map(|event| match event {
            TraceEvent::AskAnswered { step, slot, .. } => Some((*step, *slot)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [first_ask, second_ask, third_ask] = fixture.asks.as_slice() else {
        return Err(format!("expected 3 ask steps, got {:?}", fixture.asks).into());
    };
    check_assert_eq!(
        answered_slots,
        [
            (*first_ask, SlotIdx::new(1)),
            (*second_ask, SlotIdx::new(2)),
            (*third_ask, SlotIdx::new(3))
        ]
    );
    let result_slot = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::RunFinished { run, result, .. } if *run == fixture.run => Some(*result),
            _ => None,
        })
        .ok_or("missing completed run result")?;
    assert_answer_write(&events, result_slot, SlotValue::I64(103))?;
    Ok(())
}

#[test]
fn public_answer_cli_requires_original_boundary_and_answers_by_slot_in_all_formats()
-> Result<(), Box<dyn std::error::Error>> {
    let mut fixture = answer_cli_fixture()?;
    let [first_ask, second_ask, third_ask] = *fixture.asks.as_slice() else {
        return Err(format!("expected 3 ask steps, got {:?}", fixture.asks).into());
    };
    let first = wait_for_ask(&mut fixture.runtime, fixture.run, first_ask)?;
    for format in [None, Some("yaml"), Some("postcard")] {
        assert_legacy_answer_refusal_read_only(&mut fixture, first, format)?;
    }
    let (slot, first_seq) = inspect_ask_cli(&mut fixture, first)?;
    let before = observe_answer(&fixture, first_ask)?;
    let unbound = run_answer_cli(
        &mut fixture,
        "--slot",
        (slot, None),
        "--value",
        SlotValue::I64(99),
        None,
    )?;
    check_assert_eq!(unbound.status.code(), Some(2));
    check_condition!(output_stderr(&unbound).contains("--boundary-seq"));
    check_assert_eq!(observe_answer(&fixture, first_ask)?, before);
    let output = run_answer_cli(
        &mut fixture,
        "--slot",
        (slot, Some(first_seq)),
        "--value",
        SlotValue::I64(99),
        None,
    )?;
    assert_cli_answer(&output, fixture.run, None)?;
    let second = wait_for_ask(&mut fixture.runtime, fixture.run, second_ask)?;
    check_assert_eq!(
        (second.ask_step(), second.answer_slot()),
        (StepIdx::new(3), SlotIdx::new(2))
    );
    let (slot, second_seq) = inspect_ask_cli(&mut fixture, second)?;
    for format in [None, Some("yaml"), Some("postcard")] {
        assert_answer_refusal_read_only(&mut fixture, second, 3, second_seq, format)?;
        assert_answer_refusal_read_only(&mut fixture, second, slot, first_seq, format)?;
    }
    let output = run_answer_cli(
        &mut fixture,
        "--slot",
        (slot, Some(second_seq)),
        "--value",
        SlotValue::I64(101),
        Some("yaml"),
    )?;
    assert_cli_answer(&output, fixture.run, Some("yaml"))?;
    let third = wait_for_ask(&mut fixture.runtime, fixture.run, third_ask)?;
    let (slot, third_seq) = inspect_ask_cli(&mut fixture, third)?;
    let output = run_answer_cli(
        &mut fixture,
        "--slot",
        (slot, Some(third_seq)),
        "--value",
        SlotValue::I64(103),
        Some("postcard"),
    )?;
    assert_cli_answer(&output, fixture.run, Some("postcard"))?;
    for _ in 0..64 {
        fixture.runtime.tick_all()?;
    }
    assert_answer_effects(&fixture)?;
    check_assert_eq!(
        fixture
            .runtime
            .pending_boundary_snapshot(64)
            .command_queue_depth(),
        0
    );
    check_assert_eq!(fixture.runtime.counters_snapshot().runs_completed, 1);
    check_assert_eq!(
        fixture
            .runtime
            .lookup_pending_ask_ticket(fixture.run, third.ask_step()),
        None
    );
    Ok(())
}
