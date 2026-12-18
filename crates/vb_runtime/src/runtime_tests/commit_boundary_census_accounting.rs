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

fn recovered_point(
    reference: &Reference,
    shape: Shape,
    length: usize,
) -> TraceResult<(usize, Accounting)> {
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
    runtime
        .recover_and_resume(TRACE_RUN)
        .map_err(|error| TestCaseError::fail(format!("{shape:?} resume at {length}: {error:?}")))?;
    runtime
        .tick_all()
        .map_err(|error| TestCaseError::fail(format!("{shape:?} tick at {length}: {error:?}")))?;
    let after = db.events_for_run_full(TRACE_RUN)?.len();
    Ok((after, observe(&runtime)))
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
                let (after, recovered) = recovered_point(&reference, shape, length)?;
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

const RETRY_PENDING_BOUNDARY: usize = 9;

pub(super) fn retry_rows_match_after_recovery() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let reference = reference_run(Shape::Retry)?;
        let recovered = recover_from(&reference, Shape::Retry, RETRY_PENDING_BOUNDARY)?;
        prop_assert_eq!(&recovered.combined, &reference.rows);
        let Some(JournalEvent::RetryTimerScheduled { timer, .. }) = recovered.combined.get(10)
        else {
            return Err(TestCaseError::fail("missing retry timer after recovery"));
        };
        let rec_ck = crate::run_checkpoint::decode_checkpoint_payload(&timer.checkpoint)
            .map_err(|error| TestCaseError::fail(format!("recovered checkpoint: {error}")))?;
        prop_assert_eq!(rec_ck.frame.executed, 1u64, "recovered executed");
        prop_assert_eq!(
            rec_ck.frame.max_parallel_in_flight,
            0u16,
            "recovered max_parallel_in_flight"
        );
        prop_assert_eq!(
            rec_ck.journal_bytes_written,
            866u64,
            "recovered journal_bytes_written"
        );
        Ok(())
    })
}
