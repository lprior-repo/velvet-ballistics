// Child of commit_boundary_census. Seeded crash chains: a crash at one or more
// interior boundaries, then a cold restart that must complete equal to the
// reference history. Seeds come from VB_DST_SEED and VB_DST_CASES.

// SplitMix64 with wrapping arithmetic. No time, no thread ids.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

// A journal that refuses any commit that would move the durable length past
// `target`. Refusing at the target leaves the history exactly at a boundary,
// which is the crash point. The runtime is dropped after that.
struct CrashAt {
    inner: StorageRuntimeJournal,
    db: Arc<FjallJournal>,
    boundaries: Vec<usize>,
    target: usize,
}

impl CrashAt {
    fn gate(&self) -> RuntimeResult<()> {
        let length = self
            .db
            .events_for_run_full(TRACE_RUN)
            .map_err(RuntimeError::from)?
            .len();
        match self
            .boundaries
            .iter()
            .copied()
            .find(|boundary| *boundary > length)
        {
            Some(next) if next <= self.target => Ok(()),
            _ => Err(RuntimeError::UnsupportedOperation {
                operation: "crash_at_boundary",
            }),
        }
    }
}

impl RuntimeJournal for CrashAt {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.gate()?;
        self.inner.append(event)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }

    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        self.gate()?;
        self.inner.append_sequenced_batch(events, seq)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}

pub(super) fn gated_runtime(
    db: &Arc<FjallJournal>,
    boundaries: &[usize],
    target: usize,
) -> TraceResult<Runtime> {
    let journal: SharedRuntimeJournal = Arc::new(CrashAt {
        inner: StorageRuntimeJournal::strict(db.clone()),
        db: db.clone(),
        boundaries: boundaries.to_vec(),
        target,
    });
    strict_runtime(journal)
}

// Runs one crash chain: a crash at each of `picks` in turn inside one Fjall
// directory, then a final cold restart that must complete equal to the
// reference history under the projection. `label` names the case in messages.
fn crash_chain_with(
    shape: Shape,
    reference: &Reference,
    picks: &[usize],
    label: &str,
) -> TestCaseResult {
    let boundaries = reference.boundaries.clone();
    let case = format!("{label} shape {} crashes {picks:?}", shape.name());
    let dir = tempfile::tempdir()?;
    for (life, target) in picks.iter().copied().enumerate() {
        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        let mut runtime = gated_runtime(&db, &boundaries, target)?;
        if life == 0 {
            submit(&db, &mut runtime, shape)?;
        } else {
            let product = runtime.recover_product(TRACE_RUN).map_err(|error| {
                TestCaseError::fail(format!("{case}: life {life} product: {error:?}"))
            })?;
            prop_assert!(
                product.is_resumable(),
                "{}: life {} product {:?}",
                case,
                life,
                product
            );
            runtime.recover_and_resume(TRACE_RUN).map_err(|error| {
                TestCaseError::fail(format!("{case}: life {life} resume: {error:?}"))
            })?;
        }
        match drive(&mut runtime, &db, shape) {
            Ok(_) => {
                return Err(TestCaseError::fail(format!(
                    "{case}: run completed before crash point {target}"
                )));
            }
            Err(error) => {
                let rows = db.events_for_run_full(TRACE_RUN)?;
                prop_assert_eq!(
                    rows.len(),
                    target,
                    "{}: crash at {} left {} rows; error {}",
                    case,
                    target,
                    rows.len(),
                    error
                );
                let expected = reference
                    .rows
                    .get(..target)
                    .ok_or_else(|| TestCaseError::fail("crash point out of range"))?;
                if let Some(difference) = first_difference(&rows, expected) {
                    return Err(TestCaseError::fail(format!(
                        "{case}: history at crash {target}: {difference}"
                    )));
                }
            }
        }
        drop(runtime);
        drop(db);
    }

    // Final cold restart with no gate: the run must complete equal to H.
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    if picks.is_empty() {
        submit(&db, &mut runtime, shape)?;
    } else {
        let product = runtime.recover_product(TRACE_RUN).map_err(|error| {
            TestCaseError::fail(format!(
                "{case}: final product: {error:?}; rows [{}] {}",
                labels_of(&db.events_for_run_full(TRACE_RUN).unwrap_or_default()),
                fencing_summary(&db.events_for_run_full(TRACE_RUN).unwrap_or_default())
            ))
        })?;
        prop_assert!(
            product.is_resumable(),
            "{}: final product {:?}",
            case,
            product
        );
        runtime
            .recover_and_resume(TRACE_RUN)
            .map_err(|error| TestCaseError::fail(format!("{case}: final resume: {error:?}")))?;
    }
    drive(&mut runtime, &db, shape)
        .map_err(|error| TestCaseError::fail(format!("{case}: final drive: {error}")))?;
    let combined = db.events_for_run_full(TRACE_RUN)?;
    if let Some(difference) = first_difference(&combined, &reference.rows) {
        return Err(TestCaseError::fail(format!(
            "{case}: final {difference}; rows [{}] {}",
            labels_of(&combined),
            fencing_summary(&combined)
        )));
    }
    Ok(())
}

// One seeded case: a shape from `pool`, then 1 to 4 increasing crash points
// (zero when the shape has no interior boundary).
// The shape and the crash points that seed `seed_value` selects from `pool`.
pub(super) fn chain_plan(seed_value: u64, pool: &[Shape]) -> TraceResult<(Shape, Vec<usize>)> {
    let mut rng = SplitMix64(seed_value);
    let index = usize::try_from(rng.next_u64() % u64::try_from(pool.len())?)?;
    let shape = pool
        .get(index)
        .copied()
        .ok_or_else(|| TestCaseError::fail("shape index"))?;
    let reference = reference_run(shape)?;
    let interior = crash_boundaries(&reference)
        .into_iter()
        .filter(|boundary| *boundary > reference.admission_len())
        .collect::<Vec<_>>();
    let mut picks = Vec::new();
    if !interior.is_empty() {
        let count = 1 + usize::try_from(rng.next_u64() % 4)?;
        for _ in 0..count {
            let position = usize::try_from(rng.next_u64() % u64::try_from(interior.len())?)?;
            if let Some(boundary) = interior.get(position) {
                picks.push(*boundary);
            }
        }
    }
    picks.sort_unstable();
    picks.dedup();
    Ok((shape, picks))
}

fn crash_chain(seed_value: u64, pool: &[Shape]) -> TestCaseResult {
    let (shape, picks) = chain_plan(seed_value, pool)?;
    let reference = reference_run(shape)?;
    crash_chain_with(shape, &reference, &picks, &format!("seed {seed_value}"))
}

fn chains_for(pool: &[Shape]) -> TestCaseResult {
    let base = env_u64("VB_DST_SEED", 0);
    let cases = env_u64("VB_DST_CASES", 32).clamp(1, 512);
    let mut failures = Vec::new();
    for offset in 0..cases {
        let seed_value = base.wrapping_add(offset);
        if let Err(failure) = crash_chain(seed_value, pool) {
            failures.push(format!("{failure:?}"));
        }
    }
    prop_assert!(
        failures.is_empty(),
        "{} of {} crash chains failed:\n{}",
        failures.len(),
        cases,
        failures.join("\n")
    );
    Ok(())
}

#[test]
fn commit_boundary_census_seeded_crash_chains() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || chains_for(&EXACT_AND_CHAIN_SHAPES))
}

// Every chain of the retry shape: a crash at the pending first attempt and a
// second crash after the retry is scheduled once failed 13 of the default 32
// seeds, because the recovered frame restarted the action sequence number.
#[test]
fn commit_boundary_census_retry_seeded_crash_chains() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || chains_for(&[Shape::Retry]))
}
