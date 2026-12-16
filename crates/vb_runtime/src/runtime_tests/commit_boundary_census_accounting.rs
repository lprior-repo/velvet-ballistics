// Child of commit_boundary_census. Step accounting after recovery: the executed
// count and parallel limit of a recovered frame must equal the uninterrupted
// run's at the same durable length, and a retry scheduled after recovery must
// write the same rows the uninterrupted run writes.

// The live frame's executed-step count and parallel limit, or None when the
// run has no live frame.
type Accounting = Option<(u64, u16)>;

fn observe(runtime: &Runtime) -> Accounting {
    runtime
        .inspect_run_state(TRACE_RUN)
        .ok()
        .map(|run| (run.frame.executed(), run.frame.max_parallel_in_flight()))
}

fn show(value: Accounting) -> String {
    match value {
        Some((executed, max_parallel)) => format!("({executed},{max_parallel})"),
        None => "unobservable".into(),
    }
}

fn show_reference(value: Option<Accounting>) -> String {
    match value {
        Some(accounting) => show(accounting),
        None => "no tick end".into(),
    }
}

// The uninterrupted run's frame after each of its ticks, keyed by the durable
// length that tick leaves behind.
fn reference_snapshots(shape: Shape) -> TraceResult<Vec<(usize, Accounting)>> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    submit(&db, &mut runtime, shape)?;
    let mut snapshots = Vec::new();
    drive_with(&mut runtime, &db, shape, &mut |live, length| {
        snapshots.push((length, observe(live)));
    })
    .map_err(TestCaseError::fail)?;
    Ok(snapshots)
}

// Recovery from the prefix ending at `length`, then recover_and_resume and one
// tick. Returns the durable length after that tick and the frame read there.
// None when the product is not resumable.
fn recovered_point(
    reference: &Reference,
    shape: Shape,
    length: usize,
) -> TraceResult<Option<(usize, Accounting)>> {
    let prefix = reference
        .rows
        .get(..length)
        .ok_or_else(|| TestCaseError::fail("boundary out of range"))?;
    let admission = reference
        .rows
        .get(..reference.admission_len())
        .ok_or_else(|| TestCaseError::fail("admission out of range"))?;
    let workflow = shape.workflow()?;
    let contracts = shape.contracts();
    let dir = tempfile::tempdir()?;
    let db = seed(
        dir.path(),
        &workflow,
        &contracts,
        &reference.inputs,
        admission,
        prefix,
    )?;
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    match runtime.recover_product(TRACE_RUN) {
        Ok(product) if product.is_resumable() => {}
        _ => return Ok(None),
    }
    runtime
        .recover_and_resume(TRACE_RUN)
        .map_err(|error| TestCaseError::fail(format!("resume at {length}: {error:?}")))?;
    if let Err(error) = runtime.tick_all() {
        eprintln!("recovered tick at {length} of {shape:?}: {error:?}");
    }
    let after = db.events_for_run_full(TRACE_RUN)?.len();
    Ok(Some((after, observe(&runtime))))
}

#[test]
fn commit_boundary_census_recovered_step_accounting() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let mut table =
            String::from("shape            boundary  after-tick  reference    recovered\n");
        let mut observed = Vec::new();
        for shape in SHAPES {
            let reference = reference_run(shape)?;
            let snapshots = reference_snapshots(shape)?;
            let mut total = 0usize;
            let mut matched = 0usize;
            for length in crash_boundaries(&reference) {
                let Some((after, recovered)) = recovered_point(&reference, shape, length)? else {
                    continue;
                };
                let expected = snapshots
                    .iter()
                    .find(|(tick_length, _)| *tick_length == after)
                    .map(|(_, accounting)| *accounting);
                total += 1;
                let differs = expected != Some(recovered);
                if differs {
                    observed.push((shape.name(), length, after, expected, recovered));
                } else {
                    matched += 1;
                }
                table.push_str(&format!(
                    "{:<16} {:>7}  {:>10}  {:<12} {:<12}{}\n",
                    shape.name(),
                    length,
                    after,
                    show_reference(expected),
                    show(recovered),
                    if differs { "  DIFFERS" } else { "" }
                ));
            }
            table.push_str(&format!(
                "{}: {matched} of {total} resumable boundaries match\n",
                shape.name()
            ));
        }
        eprintln!("{table}");
        prop_assert_eq!(
            observed,
            Vec::<(&str, usize, usize, Option<Accounting>, Accounting)>::new(),
            "recovered accounting differs from the uninterrupted run:\n{}",
            table
        );
        Ok(())
    })
}

// Boundary 9 of the retry shape is the pending first attempt. Its recovered
// frame once restarted the executed count at zero, so the retry scheduled
// after recovery wrote a checkpoint (row 10) and a ticket (rows 13 and 14)
// that the reference never wrote. Every row must now equal the reference.
const RETRY_PENDING_BOUNDARY: usize = 9;

pub(super) fn retry_rows_match_after_recovery() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference = reference_run(Shape::Retry)?;
        let mut table = String::new();
        let mut unexpected = Vec::new();
        for length in crash_boundaries(&reference) {
            let verdict = check_boundary(&reference, Shape::Retry, length, true)?;
            table.push_str(&verdict.line);
            table.push('\n');
            for finding in &verdict.findings {
                unexpected.push(format!("len {length}: {finding}"));
            }
        }
        prop_assert_eq!(
            unexpected,
            Vec::<String>::new(),
            "retry findings:\n{}",
            table
        );

        let recovered = recover_from(&reference, Shape::Retry, RETRY_PENDING_BOUNDARY)?;
        prop_assert_eq!(recovered.combined.len(), reference.rows.len());
        let differing: Vec<usize> = recovered
            .combined
            .iter()
            .zip(reference.rows.iter())
            .enumerate()
            .filter(|(_, (got, want))| got != want)
            .map(|(index, _)| index)
            .collect();
        prop_assert_eq!(differing, Vec::<usize>::new());

        // Row 10: decode the checkpoint so a regression names the field that moved.
        let (rec_timer, ref_timer) = match (recovered.combined.get(10), reference.rows.get(10)) {
            (
                Some(JournalEvent::RetryTimerScheduled { timer: got, .. }),
                Some(JournalEvent::RetryTimerScheduled { timer: want, .. }),
            ) => (got, want),
            other => {
                return Err(TestCaseError::fail(format!(
                    "row 10 is not a RetryTimerScheduled pair: {other:?}"
                )));
            }
        };
        let rec_ck = crate::run_checkpoint::decode_checkpoint_payload(&rec_timer.checkpoint)
            .map_err(|error| TestCaseError::fail(format!("recovered checkpoint: {error}")))?;
        let ref_ck = crate::run_checkpoint::decode_checkpoint_payload(&ref_timer.checkpoint)
            .map_err(|error| TestCaseError::fail(format!("reference checkpoint: {error}")))?;
        prop_assert_eq!(rec_ck.frame.executed, 1u64, "recovered executed");
        prop_assert_eq!(
            rec_ck.frame.max_parallel_in_flight,
            0u16,
            "recovered max_parallel_in_flight"
        );
        prop_assert_eq!(ref_ck.frame.executed, 1u64, "reference executed");
        prop_assert_eq!(
            ref_ck.frame.max_parallel_in_flight,
            0u16,
            "reference max_parallel_in_flight"
        );
        prop_assert_eq!(
            rec_ck.frame.clone(),
            ref_ck.frame.clone(),
            "checkpoint frame"
        );
        prop_assert_eq!(rec_ck.version, ref_ck.version, "checkpoint version");
        prop_assert_eq!(rec_ck.run_id, ref_ck.run_id, "checkpoint run_id");
        prop_assert_eq!(
            rec_ck.artifact_digest,
            ref_ck.artifact_digest,
            "artifact_digest"
        );
        prop_assert_eq!(
            rec_ck.workflow_digest,
            ref_ck.workflow_digest,
            "workflow_digest"
        );
        prop_assert_eq!(rec_ck.run_attempt, ref_ck.run_attempt, "run_attempt");
        prop_assert_eq!(rec_ck.retry_step, ref_ck.retry_step, "retry_step");
        prop_assert_eq!(rec_ck.prior_seq, ref_ck.prior_seq, "prior_seq");
        prop_assert_eq!(&rec_ck.value_store, &ref_ck.value_store, "value_store");
        prop_assert_eq!(
            &rec_ck.action_attempts,
            &ref_ck.action_attempts,
            "action_attempts"
        );
        prop_assert_eq!(&rec_ck.admission, &ref_ck.admission, "admission");
        prop_assert_eq!(
            rec_ck.run_started_millis,
            ref_ck.run_started_millis,
            "run_started"
        );
        prop_assert_eq!(
            &rec_ck.collect_states,
            &ref_ck.collect_states,
            "collect_states"
        );
        // The journal byte count once ran 2 bytes ahead of the reference.
        prop_assert_eq!(
            rec_ck.journal_bytes_written,
            866u64,
            "recovered journal_bytes_written"
        );
        prop_assert_eq!(
            ref_ck.journal_bytes_written,
            866u64,
            "reference journal_bytes_written"
        );
        prop_assert_eq!(
            &rec_ck.action_contracts,
            &ref_ck.action_contracts,
            "action_contracts"
        );
        prop_assert_eq!(&rec_timer.failed_ticket, &ref_timer.failed_ticket);
        prop_assert_eq!(rec_timer.next_attempt, ref_timer.next_attempt);
        prop_assert_eq!(rec_timer.generation, ref_timer.generation);
        prop_assert_eq!(rec_timer.scheduled_unix_ms, ref_timer.scheduled_unix_ms);
        prop_assert_eq!(rec_timer.deadline_unix_ms, ref_timer.deadline_unix_ms);

        // Rows 13 and 14: the re-scheduled action's ticket and its completion
        // carry the reference sequence number and idempotency key.
        for index in [13usize, 14] {
            let got = format!("{:?}", recovered.combined.get(index));
            let want = format!("{:?}", reference.rows.get(index));
            prop_assert_eq!(
                got,
                want,
                "row {} differs from the reference",
                index
            );
        }
        Ok(())
    })
}
