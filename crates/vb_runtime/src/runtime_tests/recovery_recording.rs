// What recovery answers for whole, cut and damaged histories. Each history is tried
// with every cut, and with one row dropped,
// written twice, swapped with the next or changed in one byte, both with the gap in the
// row numbers that this leaves and numbered again. A damaged history is looked at right
// behind the damage and at its end. VB_RECORD=<file> writes what the code answers now, and
// VB_DEEP=1 looks at more damage than this test has time for.

use std::fmt::Write as _;

// Review at 3b387ef39 against 63fe0e435, replaying the same 19 old journals:
// all 8,442 driver answers and the 780 resumable positions agree. Whole recovery
// materializes 306 source stores and retires three exhausted collect states.
// 155 damaged summaries now fail edge checks, 195 refusals change reason, and
// 518 former refusals yield terminal_state only (together and immediate retry).
// A terminal summary is not validation of every damaged row or authority to run.
// Fresh histories also change trace/journal limits, including nested checkpoints.
// Resetting attempts on redrive adds three rows to retried_now and five to
// retried_later. The new recording covers 8,560 probes of each reader.
const RECORDED: &str = include_str!("../../tests/fixtures/checkpoint/recorded.txt");
/// How far behind a damaged row recovery is asked again, and how many bytes of it change.
#[derive(Clone, Copy)]
struct Depth {
    near: usize,
    flips: usize,
}

fn depth() -> Depth {
    match std::env::var_os("VB_DEEP") {
        Some(_) => Depth { near: 5, flips: 6 },
        None => Depth { near: 1, flips: 1 },
    }
}

fn numbered(row: &J, number: u64) -> J {
    let mut row = row.clone();
    match &mut row {
        J::RunContinuation { .. } => {}
        J::RetryTimerScheduled { seq, .. }
        | J::RunAccepted { seq, .. }
        | J::RunAdmission { seq, .. }
        | J::RetryCheckpoint { seq, .. }
        | J::StepStarted { seq, .. }
        | J::StepSucceeded { seq, .. }
        | J::StepFailed { seq, .. }
        | J::ActionScheduled { seq, .. }
        | J::ActionCompletedEvent { seq, .. }
        | J::ActionScheduledTicket { seq, .. }
        | J::ActionCompletedEnvelope { seq, .. }
        | J::ActionFailedEvent { seq, .. }
        | J::ActionAbandoned { seq, .. }
        | J::SlotWrittenEvent { seq, .. }
        | J::WaitScheduledEvent { seq, .. }
        | J::AskScheduledEvent { seq, .. }
        | J::AskAnsweredEvent { seq, .. }
        | J::WaitResolvedEvent { seq, .. }
        | J::RetryScheduledEvent { seq, .. }
        | J::RunCancelled { seq, .. }
        | J::RunKilled { seq, .. }
        | J::RunFinished { seq, .. }
        | J::PolicyDecisionEvent { seq, .. }
        | J::RunFailedEvent { seq, .. }
        | J::RunResumed { seq, .. }
        | J::RunRetried { seq, .. }
        | J::RunAnswered { seq, .. }
        | J::AskTimedOutEvent { seq, .. }
        | J::GateDecisionEvent { seq, .. }
        | J::CompatibilityDecisionEvent { seq, .. }
        | J::RunAdmissionBudget { seq, .. }
        | J::GateOpenedEvent { seq, .. }
        | J::TenantAdmissionEvent { seq, .. }
        | J::GateOpenedBoundEvent { seq, .. }
        | J::GateDecisionBoundEvent { seq, .. }
        | J::RunBudgetOriginEvent { seq, .. }
        | J::SuspensionDeadlineEvent { seq, .. } => *seq = vb_storage::EventSeq::new(number),
    }
    row
}

fn renumbered(rows: &[J]) -> Vec<J> {
    let from = rows.first().map_or(0, |row| row.seq().get());
    (from..)
        .zip(rows)
        .map(|(number, row)| numbered(row, number))
        .collect()
}

/// The row with one byte changed, if that is still a row.
fn flipped(row: &J, salt: usize) -> Option<J> {
    let mut bytes = postcard::to_allocvec(row).ok()?;
    let at = (salt * 7919 + 3) % bytes.len();
    bytes[at] = bytes[at].wrapping_add(1 + u8::try_from(salt % 3).ok()?);
    let changed: J = postcard::from_bytes(&bytes).ok()?;
    (changed != *row).then_some(changed)
}

/// Every way in which row `at` can be damaged, by name.
fn damaged(rows: &[J], at: usize, flips: usize) -> Vec<(String, Vec<J>)> {
    let mut found = Vec::new();
    let mut shapes = vec![("drop", rows.to_vec()), ("twice", rows.to_vec())];
    shapes[0].1.remove(at);
    shapes[1].1.insert(at, rows[at].clone());
    if at + 1 < rows.len() {
        let mut swapped = rows.to_vec();
        swapped.swap(at, at + 1);
        shapes.push(("swap", swapped));
    }
    for (name, rows) in shapes {
        found.push((format!("{name}+"), renumbered(&rows)));
        found.push((name.to_owned(), rows));
    }
    for salt in 0..flips {
        if let Some(row) = flipped(&rows[at], salt * 31 + at) {
            let mut rows = rows.to_vec();
            rows[at] = row;
            found.push((format!("flip{salt}"), rows));
        }
    }
    found
}

struct Recorder<'a> {
    world: &'a World,
    plan: &'a CompiledWorkflow,
    /// Refusals by their text, numbered as they come.
    refusals: BTreeMap<String, usize>,
    out: String,
}

impl Recorder<'_> {
    fn word<T: std::fmt::Debug>(&mut self, answer: Result<T, String>) -> String {
        match answer {
            Ok(state) => {
                let hash = blake3::hash(format!("{state:?}").as_bytes()).to_hex();
                hash.as_str().chars().take(6).collect()
            }
            Err(refusal) => {
                let next = self.refusals.len();
                let number = *self.refusals.entry(refusal.clone()).or_insert(next);
                if number == next {
                    let _ = writeln!(self.out, "!{number} = {refusal}");
                }
                format!("!{number}")
            }
        }
    }

    /// The whole recovery, and the replay driver alone.
    fn ask(&mut self, rows: &[J]) -> Check<String> {
        let db = self.world.db.clone();
        let whole = timed(self.world.clock, || {
            let policy = PolicyAuthority::Runtime;
            self.world
                .runtime
                .recover_product_from(RUN, rows.to_vec(), db, policy)
        });
        if let Ok(product) = &whole
            && product.summary().terminal.is_some()
        {
            check_condition!(matches!(product, RuntimeRecoveryProduct::CannotResume(_)));
        }
        let whole = whole.map_err(|error| error.to_string());
        let whole = self.word(whole);
        let inputs: Vec<_> = self
            .plan
            .input_slots()
            .iter()
            .map(|input| (input.slot, SlotValue::I64(19), Taint::Secret))
            .collect();
        let alone = vb_storage::recovery::replay_retried_run(rows, self.plan, &inputs, None, &[]);
        let alone = alone
            .map(|replay| (replay.replay, replay.collect_snapshots))
            .map_err(|error| error.to_string());
        let alone = self.word(alone);
        Ok(format!("{whole}/{alone}"))
    }

    fn record(&mut self, plan: &str, rows: &[J]) -> Check {
        for cut in 0..=rows.len() {
            let answer = self.ask(&rows[..cut])?;
            writeln!(self.out, "{plan} cut {cut} {answer}")?;
        }
        let depth = depth();
        for at in 0..rows.len() {
            for (damage, rows) in damaged(rows, at, depth.flips) {
                let mut answers = Vec::new();
                for cut in (at + 1..at + 1 + depth.near).chain([rows.len()]) {
                    if let Some(rows) = rows.get(..cut) {
                        answers.push(self.ask(rows)?);
                    }
                }
                writeln!(self.out, "{plan} {damage} {at} {}", answers.join(" "))?;
            }
        }
        Ok(())
    }
}

fn written(row: &J) -> Result<String, postcard::Error> {
    let bytes = postcard::to_allocvec(row)?;
    let digits = bytes.iter().map(|byte| format!("{byte:02x}"));
    Ok(digits.collect::<String>() + "\n")
}

fn row_of(line: &str) -> Check<J> {
    let bytes = line
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| -> Check<u8> { Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?) })
        .collect::<Check<Vec<_>>>()?;
    Ok(postcard::from_bytes(&bytes)?)
}

fn record_case(case: Case) -> Check<String> {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let (world, plan) = history(case)?;
    let mut rows = world.db.events_for_run_full(RUN)?;
    if let Some(folder) = std::env::var_os("VB_ROWS_OUT") {
        let lines: Result<Vec<String>, _> = rows.iter().map(written).collect();
        std::fs::write(
            std::path::Path::new(&folder).join(case.name),
            lines?.concat(),
        )?;
    }
    if let Some(folder) = std::env::var_os("VB_ROWS_IN") {
        let lines = std::fs::read_to_string(std::path::Path::new(&folder).join(case.name))?;
        rows = lines.lines().map(row_of).collect::<Check<_>>()?;
    }
    let mut recorder = Recorder {
        world: &world,
        plan: &plan,
        refusals: BTreeMap::new(),
        out: String::new(),
    };
    recorder.record(case.name, &rows)?;
    Ok(recorder.out)
}

#[test]
fn recovery_answers_every_cut_and_every_damage_as_recorded() -> Check {
    let answers = std::thread::scope(|scope| {
        let cases = CASES.map(|case| {
            scope
                .spawn(move || record_case(case).map_err(|error| format!("{}: {error}", case.name)))
        });
        cases.map(|case| {
            case.join()
                .unwrap_or_else(|_| Err("a panic above".to_owned()))
        })
    });
    let mut found = String::new();
    for answer in answers {
        found.push_str(&answer?);
    }
    let mut expected = RECORDED.to_owned();
    if let Some(path) = std::env::var_os("VB_RECORD") {
        std::fs::write(&path, &found)?;
        expected = std::fs::read_to_string(path)?;
    }
    for (line, (found, recorded)) in found.lines().zip(expected.lines()).enumerate() {
        check_assert_eq!(found, recorded, "line {}", line + 1);
    }
    check_assert_eq!(found.lines().count(), expected.lines().count());
    Ok(())
}
