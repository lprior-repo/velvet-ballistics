// The promise of a checkpoint: continue(load(store(fold(0..S))), S..T) == fold(0..T), for
// every pause S and every end T of every history, and fold(0..T) is what a recovery from all
// rows says. Compared is the whole recovery command.

use crate::recovery::image::{self, ImageRefusal};
use crate::runtime::recovery_fold::{RecoveryFold, RunKnowledge};
use crate::runtime::run_image::{HeadRows, RunImage};
use crate::shard::types::RecoverRunCommand;

/// A recovery command, or how the run ended, or why there is none.
type Outcome = Result<Result<RecoverRunCommand, String>, String>;

fn outcome(product: crate::RuntimeResult<RuntimeRecoveryProduct>) -> Outcome {
    match product.map_err(|error| error.to_string())? {
        RuntimeRecoveryProduct::Resumable(product) => Ok(Ok(product.into_recover_command())),
        over => Ok(Err(format!("{over:?}"))),
    }
}

/// A command without values means the values that the source brings. The replay names them.
fn with_values(mut said: Outcome, known: &RunKnowledge) -> Outcome {
    if let Ok(Ok(command)) = &mut said
        && command.restored_store.is_none()
        && command.retry_checkpoint.is_none()
    {
        let plan = &known.recovered.workflow;
        let mut store = vb_core::ValueStore::with_max_slots(plan.resource_contract().max_slots);
        if let Some(metadata) = plan.source_metadata() {
            vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)
                .map_err(|error| error.to_string())?;
        }
        command.restored_store = Some(store.checkpoint_v1());
    }
    said
}

struct Story {
    world: World,
    known: RunKnowledge,
    rows: Vec<J>,
    /// How many rows the live run had written at each of its pauses.
    pauses: Vec<usize>,
}

fn story(case: Case) -> Check<Story> {
    let mut pauses = Vec::new();
    let (world, _plan) = history_seen(case, |rows| pauses.push(rows))?;
    let rows = world.db.events_for_run_full(RUN)?;
    let head = read(HeadRows::default(), &rows);
    let known = world.runtime.run_knowledge(RUN, &head)?;
    Ok(Story {
        world,
        known,
        rows,
        pauses,
    })
}

impl Story {
    fn at<T>(&self, act: impl FnOnce() -> T) -> T {
        timed(self.world.clock, act)
    }

    fn replay_all_rows(&self, rows: &[J]) -> Outcome {
        let policy = PolicyAuthority::Runtime;
        let (runtime, db) = (&self.world.runtime, self.world.db.clone());
        let product = self.at(|| runtime.recover_product_from(RUN, rows.to_vec(), db, policy));
        with_values(outcome(product), &self.known)
    }

    fn says(&self, fold: &RecoveryFold<'_>) -> Outcome {
        outcome(self.at(|| fold.product(&self.world.runtime)))
    }
}

/// Fails with the lines that differ. A whole command is too long to read.
fn same<T: PartialEq + std::fmt::Debug>(left: &T, right: &T, place: &str) {
    let (left_text, right_text) = (format!("{left:#?}"), format!("{right:#?}"));
    let lines = left_text.lines().zip(right_text.lines());
    let differ = lines.filter(|(left, right)| left != right).take(6);
    let differ: Vec<_> = differ.map(|(l, r)| (l.trim(), r.trim())).collect();
    assert!(left == right, "{place}: {differ:?}");
}

/// Where a fold says less than a recovery from all rows: the journal ends in the middle of
/// a step, and only a summary goes on from there. No image is taken at such a place.
type Gaps = BTreeSet<String>;

fn stores_and_goes_on(story: &Story) -> Check<Gaps> {
    let rows = &story.rows;
    let mut fold = RecoveryFold::new(&story.known);
    let mut said = vec![story.says(&fold)];
    let mut images: Vec<Option<RunImage>> = vec![None];
    let mut gaps = Gaps::new();
    for (at, row) in rows.iter().enumerate() {
        fold.push(row);
        said.push(story.says(&fold));
        images.push(fold.image());
        let whole = story.replay_all_rows(&rows[..=at]);
        match (&said[at + 1], whole) {
            (Ok(fold), Ok(whole)) => same(fold, &whole, &format!("behind row {at}")),
            (Err(_), Err(_)) => check_condition!(images[at + 1].is_none(), "behind row {at}"),
            (Err(less), Ok(whole)) => {
                check_condition!(images[at + 1].is_none(), "behind row {at}");
                let less = less.rsplit(": ").next().unwrap_or(less);
                let all_rows = if whole.is_ok() {
                    "resume"
                } else {
                    "do not resume"
                };
                gaps.insert(format!("{less} | all rows {all_rows}"));
            }
            (Ok(more), Err(whole)) => {
                return Err(format!(
                    "behind row {at}: more than all rows, which say {whole}; {:.90}",
                    format!("{more:?}")
                )
                .into());
            }
        }
    }
    for pause in &story.pauses {
        check_condition!(
            images[*pause].is_some(),
            "no image at the pause behind {pause}"
        );
    }
    for (from, image) in images.iter().enumerate() {
        let Some(image) = image else { continue };
        let read = RunImage::load(&image.store()?)?;
        check_assert_eq!(&read, image);
        check_assert_eq!(read.covers().last.get() + 1, u64::try_from(from)?);
        let mut fold = RecoveryFold::from_image(&story.known, read)?;
        same(&story.says(&fold), &said[from], &format!("at {from}"));
        for (to, row) in rows.iter().enumerate().skip(from) {
            fold.push(row);
            let place = format!("from {from} to {}", to + 1);
            same(&story.says(&fold), &said[to + 1], &place);
            same(&fold.image(), &images[to + 1], &place);
        }
    }
    Ok(gaps)
}

#[test]
fn a_stored_recovery_goes_on_as_if_it_had_never_stopped() -> Check {
    let mut gaps = Gaps::new();
    std::thread::scope(|scope| -> Check {
        let cases = CASES.map(|case| {
            let goes_on = move || {
                install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
                story(case)
                    .and_then(|story| stores_and_goes_on(&story))
                    .map_err(|error| error.to_string())
            };
            (case.name, scope.spawn(goes_on))
        });
        for (name, case) in cases {
            let less = case.join().map_err(|_| format!("{name}: see above"))?;
            gaps.extend(less.map_err(|error| format!("{name}: {error}"))?);
        }
        Ok(())
    })?;
    check_assert_eq!(Vec::from_iter(gaps.iter().map(String::as_str)), LESS);
    Ok(())
}

mod historical_release {
    use super::*;
    include!("historical_release.rs");
}

/// What the release before wrote: a second pass went on at the attempt that the first one
/// had reached.
const OLDER: [(&str, &str); 2] = [
    (
        "gates_in_loop",
        include_str!("../../tests/fixtures/checkpoint/older_gates_in_loop.txt"),
    ),
    (
        "serial_loop",
        include_str!("../../tests/fixtures/checkpoint/older_serial_loop.txt"),
    ),
];

#[test]
fn a_run_of_the_older_release_is_stored_and_goes_on_the_same() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    // Both journals used serial_loop. Retain its strict CompiledIrRecord from
    // a29b4f4c2: resubmission under a newer verifier gives a different digest.
    let retained: vb_storage::CompiledIrRecord = postcard::from_bytes(include_bytes!(
        "../../tests/fixtures/checkpoint/older_serial_loop.postcard"
    ))?;
    for (name, rows) in OLDER {
        let mut story = story(find(name)?)?;
        let rows = rows.lines().map(row_of).collect::<Check<Vec<_>>>()?;
        let Some(J::RunAdmissionBudget {
            artifact_digest, ..
        }) = rows.get(1)
        else {
            return Err("missing historical admission".into());
        };
        check_assert_eq!(
            *artifact_digest,
            retained.digest,
            "{name}: wrong retained artifact"
        );
        // Inputs are bound to the admitted artifact too. Recreate the original
        // submission in an empty run journal, never mixing in today's run record.
        let plan = &story.known.recovered.workflow;
        let current = story
            .world
            .db
            .run_inputs(RUN)?
            .ok_or("missing fixture inputs")?;
        let inputs = RunInputsRecord::new(
            RUN,
            retained.digest,
            current.source_digest(),
            plan,
            current.inputs().into(),
        )?;
        let historical = world(plan, story.world.clock)?;
        historical.db.put_compiled_ir(&retained)?;
        historical.db.append_runtime_admission_batch(
            &rows[..ADMISSION_ROWS],
            &inputs,
            vb_storage::DurabilityProfile::Strict,
        )?;
        historical.db.append_strict_batch(&rows[ADMISSION_ROWS..])?;
        check_assert_eq!(historical.db.events_for_run_full(RUN)?, rows);
        story.world = historical;
        check_assert_ne!(rows, story.rows, "{name} is written as before");
        story.pauses = story
            .pauses
            .iter()
            .copied()
            .filter(|at| rows.get(..*at) == story.rows.get(..*at))
            .collect();
        let older = rows
            .iter()
            .zip(&story.rows)
            .position(|(older, new)| older != new);
        // The older journal, not a fresh submission, owns the admission in every image.
        let head = read(HeadRows::default(), &rows);
        story.known = story.world.runtime.run_knowledge(RUN, &head)?;
        story.rows = rows;
        check_condition!(
            Some(last_image(&story)?.0) > older,
            "{name}: no image holds an older row"
        );
        stores_and_goes_on(&story)?;
    }
    Ok(())
}

/// What the fold says there, and whether a recovery from all rows would go on.
const LESS: &[&str] = &[
    "incomplete step receipt | all rows do not resume",
    "incomplete step receipt | all rows resume",
    "terminal receipt missing | all rows do not resume",
    "the rows end in a decision | all rows do not resume",
    "the rows end in a decision | all rows resume",
    "the run is over | all rows do not resume",
    "unsupported or out-of-order bound event ActionAbandoned | all rows do not resume",
];

/// The image of the last pause of a case.
fn last_image(story: &Story) -> Check<(usize, RunImage)> {
    let mut fold = RecoveryFold::new(&story.known);
    let mut last = None;
    for (at, row) in story.rows.iter().enumerate() {
        fold.push(row);
        last = fold.image().map(|image| (at + 1, image)).or(last);
    }
    Ok(last.ok_or("the run never paused")?)
}

fn find(name: &str) -> Check<Case> {
    let case = CASES.into_iter().find(|case| case.name == name);
    Ok(case.ok_or("no such case")?)
}

/// The place of the format, of the rules and of the length in the head of an image.
const FORMAT_AT: usize = 4;
const RULES_AT: usize = 6;

#[test]
fn a_damaged_or_foreign_image_is_refused_by_name() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let story = story(find("gates_in_loop")?)?;
    let bytes = last_image(&story)?.1.store()?;
    for at in 0..bytes.len() {
        let mut damaged = bytes.clone();
        damaged[at] ^= 0x10;
        check_condition!(RunImage::load(&damaged).is_err(), "byte {at} may change");
        check_condition!(
            RunImage::load(&bytes[..at]).is_err(),
            "{at} bytes are enough"
        );
    }
    let changed = |at: usize| {
        let mut damaged = bytes.clone();
        damaged[at] ^= 1;
        RunImage::load(&damaged).err()
    };
    check_assert_eq!(changed(0), Some(ImageRefusal::Foreign));
    check_assert_eq!(changed(FORMAT_AT), Some(ImageRefusal::Format));
    check_assert_eq!(changed(RULES_AT), Some(ImageRefusal::Rules));
    check_assert_eq!(changed(20), Some(ImageRefusal::Digest));
    check_assert_eq!(changed(bytes.len() - 1), Some(ImageRefusal::Digest));
    let longer = [bytes.as_slice(), &[0]].concat();
    check_assert_eq!(RunImage::load(&longer).err(), Some(ImageRefusal::Length));
    let body = image::open(&bytes)?;
    let longer = image::seal(&[body, &[0]].concat())?;
    let unread = Some(ImageRefusal::Body { part: "body" });
    check_assert_eq!(RunImage::load(&longer).err(), unread);
    let largest = image::MAX_IMAGE_BYTES - (bytes.len() - body.len());
    check_condition!(image::open(&image::seal(&vec![0; largest])?).is_ok());
    check_assert_eq!(
        image::seal(&vec![0; largest + 1]).err(),
        Some(ImageRefusal::TooLarge)
    );
    let too_large = vec![0; image::MAX_IMAGE_BYTES + 1];
    let too_large = [&bytes[..14], &too_large].concat();
    check_assert_eq!(image::open(&too_large).err(), Some(ImageRefusal::TooLarge));
    Ok(())
}

#[test]
fn an_image_of_another_run_or_plan_is_refused() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let here = story(find("wait")?)?;
    let there = story(find("question")?)?;
    let (rows, image) = last_image(&here)?;
    let runtime = &here.world.runtime;
    let foreign = RunId::new(1);
    let covered_digest = RunImage::rows_digest(&here.rows[..rows])?;
    let refused = here.at(|| {
        runtime.recover_product_from_image(
            foreign,
            image.clone(),
            &here.rows[..rows],
            covered_digest,
            &[],
        )
    });
    let refusal = ImageRefusal::Run {
        expected: foreign,
        found: RUN,
    };
    check_assert_eq!(
        refused.map_err(|error| error.to_string()).err(),
        Some(format!("durable recovery failed: {refusal}"))
    );
    check_assert_eq!(
        RecoveryFold::from_image(&there.known, image.clone()).err(),
        Some(ImageRefusal::Plan)
    );
    // The way that a start will take: the image and the rows behind it.
    let behind = &here.rows[rows..];
    let covered_digest = RunImage::rows_digest(&here.rows[..rows])?;
    let product = here.at(|| {
        runtime.recover_product_from_image(
            RUN,
            image.clone(),
            &here.rows[..rows],
            covered_digest,
            behind,
        )
    });
    let over = "durable recovery failed: only all rows can tell: the run is over";
    check_assert_eq!(outcome(product), Err(over.to_owned()));
    let product = here.at(|| {
        runtime.recover_product_from_image(RUN, image, &here.rows[..rows], covered_digest, &[])
    });
    check_assert_eq!(outcome(product), here.replay_all_rows(&here.rows[..rows]));
    let stored = here.at(|| runtime.image_of_rows(RUN, &here.rows[..rows]))?;
    check_assert_eq!(stored, Some(last_image(&here)?.1));
    Ok(())
}

/// The bytes of three images. If this fails and the format did not change on purpose, old
/// images would be misread. If it did, raise `FORMAT`; `VB_WRITE_FIXTURES` writes the file.
const IMAGES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/checkpoint/images.txt"
);

#[test]
fn the_bytes_of_an_image_stay_as_they_are() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let mut found = String::new();
    for name in ["retry_later", "gates_in_loop", "together", "collect"] {
        let story = story(find(name)?)?;
        let mut fold = RecoveryFold::new(&story.known);
        let waits = story.pauses.len() / 2;
        for row in &story.rows[..story.pauses[waits]] {
            fold.push(row);
        }
        let bytes = fold.image().ok_or("no image")?.store()?;
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        writeln!(found, "{name} {hex}")?;
    }
    if std::env::var_os("VB_WRITE_FIXTURES").is_some() {
        std::fs::write(IMAGES, &found)?;
    }
    let golden = std::fs::read_to_string(IMAGES)?;
    check_condition!(found == golden, "the bytes of an image changed");
    Ok(())
}

/// Update this after an edit that reads and replays every row as before. If the same rows
/// now lead to another state, raise `RULES_VERSION` too: images of older code are then
/// ignored.
const REVIEWED_RULES: (u32, &str) = (
    3,
    "93a21d48512e27c2cca5007a7fcc1c82ba8d63267cdd6d0a924b09055255b758",
);

fn rule_sources(path: &std::path::Path, found: &mut Vec<std::path::PathBuf>) -> Check {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if name.contains("test") || name.contains("model") || name.contains("kani") {
        return Ok(());
    }
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            rule_sources(&entry?.path(), found)?;
        }
    } else if path.extension().is_some_and(|extension| extension == "rs") {
        found.push(path.to_path_buf());
    }
    Ok(())
}

#[test]
fn a_change_of_the_replay_is_reviewed_for_changed_rules() -> Check {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for source in [
        "src/recovery/accounting",
        "src/recovery/full",
        "src/recovery/readers",
        "src/recovery/readers.rs",
        "src/runtime/recovery_product",
        "src/runtime/retry_recovery",
        "src/runtime/retry_recovery.rs",
        "src/runtime/retry_validation.rs",
        "src/runtime/recovery_collect_binding.rs",
        "src/manual_gate/bound_recovery.rs",
        "src/manual_gate/replay.rs",
        "src/primitives/collect",
        "src/shard/issued.rs",
        "../vb_core/src/replay",
        "../vb_storage/src/recovery/complete_scalar",
        "../vb_storage/src/recovery/complete_scalar.rs",
        "../vb_storage/src/recovery/hydrate_support.rs",
        "../vb_storage/src/recovery/hydrate_support/provenance.rs",
        "../vb_storage/src/recovery/hydrate/accounting.rs",
        "../vb_storage/src/recovery/hydrate/classify/recovery_hydration_refusal.rs",
        "../vb_storage/src/recovery/replay/core/full.rs",
        "../vb_storage/src/recovery/replay/core/full",
        "../vb_storage/src/recovery/replay/owned_for_each_summary.rs",
        "../vb_storage/src/recovery/run_attempt_kernel.rs",
    ] {
        rule_sources(&root.join(source), &mut found)?;
    }
    found.sort();
    let mut hasher = blake3::Hasher::new();
    for path in &found {
        hasher.update(&std::fs::read(path)?);
    }
    let source = hasher.finalize().to_hex().to_string();
    check_assert_eq!((image::RULES_VERSION, source.as_str()), REVIEWED_RULES);
    Ok(())
}

/// A digest does not help against an image that was written wrong. Whatever its parts say,
/// reading it and going on from it ends in a recovery or in a refusal.
#[test]
fn damaged_rows_behind_an_image_refuse_open_retry_recovery() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let story = story(find("retry_later")?)?;
    let timer = story
        .rows
        .iter()
        .position(|row| matches!(row, J::RetryTimerScheduled { .. }))
        .ok_or("no delayed retry")?;
    let end = story
        .pauses
        .iter()
        .copied()
        .find(|&cut| cut > timer)
        .ok_or("no retry pause")?;
    let mut fold = RecoveryFold::new(&story.known);
    let mut before = None;
    for (index, row) in story.rows[..timer].iter().enumerate() {
        fold.push(row);
        if let Some(image) = fold.image() {
            before = Some((index + 1, image));
        }
    }
    let (covered, image) = before.ok_or("no image before retry timer")?;
    let head = &story.rows[..covered];
    let digest = RunImage::rows_digest(head)?;
    let recover = |tail: &[J]| {
        story.at(|| {
            story
                .world
                .runtime
                .recover_product_from_image(RUN, image.clone(), head, digest, tail)
        })
    };
    // End at the open retry, not run completion (which alone refuses image replay).
    let tail = &story.rows[covered..end];
    let RuntimeRecoveryProduct::Resumable(clean) = recover(tail)? else {
        return Err("clean retry tail was not resumable".into());
    };
    check_condition!(
        clean
            .into_recover_command()
            .boundary
            .retry_timer()
            .is_some()
    );
    // Repeat a real serialized row across the image boundary. Changing a postcard
    // discriminant can fail decoding before the recovery code sees any damage.
    let bytes = postcard::to_allocvec(head.last().ok_or("empty image")?)?;
    let duplicate: J = postcard::from_bytes(&bytes)?;
    check_assert_eq!(duplicate.seq(), image.covers().last);
    let mut damaged = vec![duplicate];
    damaged.extend_from_slice(tail);
    let result = recover(&damaged);
    check_condition!(
        result.is_err(),
        "damaged retry tail was accepted from an image"
    );
    let error = result.err().ok_or("missing sequence refusal")?;
    check_condition!(
        error
            .to_string()
            .contains("incomplete bound event sequence"),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn damaged_final_retry_tail_is_refused_from_the_last_image() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let story = story(find("retry_later")?)?;
    let (covered, image) = last_image(&story)?;
    let (head, tail) = story.rows.split_at(covered);
    let digest = RunImage::rows_digest(head)?;
    let mut damaged = tail.to_vec();
    let row = damaged.first_mut().ok_or("image has no tail")?;
    *row = head.last().ok_or("empty image")?.clone();
    check_assert_ne!(damaged, tail);
    let result = story.at(|| {
        story
            .world
            .runtime
            .recover_product_from_image(RUN, image, head, digest, &damaged)
    });
    check_condition!(
        result.is_err(),
        "damaged final retry tail was accepted from an image"
    );
    Ok(())
}

#[test]
fn inconsistent_image_parts_are_refused_before_replay() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let story = story(find("wait")?)?;
    let (covered, mut image) = last_image(&story)?;
    image.last = vb_storage::EventSeq::new(image.last.get().saturating_sub(1));
    let digest = RunImage::rows_digest(&story.rows[..covered])?;
    let result = story.at(|| {
        story.world.runtime.recover_product_from_image(
            RUN,
            image,
            &story.rows[..covered],
            digest,
            &story.rows[covered..],
        )
    });
    check_condition!(result.is_err(), "inconsistent image parts were accepted");
    Ok(())
}

#[test]
fn an_image_with_a_wrong_part_never_panics() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let mut read_wrong = 0;
    for name in ["gates_in_wait", "retry_later", "collect"] {
        let story = story(find(name)?)?;
        let (rows, image) = last_image(&story)?;
        let bytes = image.store()?;
        let body = image::open(&bytes)?;
        for at in 0..body.len() {
            let mut wrong = body.to_vec();
            wrong[at] = wrong[at].wrapping_add(1);
            let Ok(image) = RunImage::load(&image::seal(&wrong)?) else {
                continue;
            };
            let Ok(mut fold) = RecoveryFold::from_image(&story.known, image) else {
                continue;
            };
            read_wrong += 1;
            let _said = story.says(&fold);
            for row in &story.rows[rows..] {
                fold.push(row);
                let _said = story.says(&fold);
            }
        }
    }
    check_condition!(read_wrong > 100, "only {read_wrong} wrong images were read");
    Ok(())
}

#[test]
fn full_pause_product_names_the_exact_source_store_without_test_normalization() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let story = story(find("wait")?)?;
    let (cut, image) = last_image(&story)?;
    let rows = &story.rows[..cut];
    let runtime = &story.world.runtime;
    let full = story.at(|| {
        runtime.recover_product_from(
            RUN,
            rows.to_vec(),
            story.world.db.clone(),
            PolicyAuthority::Runtime,
        )
    })?;
    let digest = RunImage::rows_digest(rows)?;
    let resumed = story.at(|| runtime.recover_product_from_image(RUN, image, rows, digest, &[]))?;
    check_assert_eq!(full, resumed);
    let RuntimeRecoveryProduct::Resumable(product) = full else {
        return Err("wait pause did not resume".into());
    };
    let plan = &story.known.recovered.workflow;
    let mut expected = vb_core::ValueStore::with_max_slots(plan.resource_contract().max_slots);
    if let Some(metadata) = plan.source_metadata() {
        vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut expected)?;
    }
    check_assert_eq!(
        product.into_recover_command().restored_store,
        Some(expected.checkpoint_v1())
    );
    Ok(())
}

#[test]
fn raw_question_pause_keeps_nonempty_source_symbols_and_capacity() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let here = story(find("question")?)?;
    let (cut, image) = last_image(&here)?;
    let rows = &here.rows[..cut];
    let plan = &here.known.recovered.workflow;
    let symbols = plan.source_metadata().ok_or("missing source")?.symbols();
    check_condition!(symbols.iter().any(|symbol| symbol.as_ref() == "go on?"));
    let runtime = &here.world.runtime;
    let full = here.at(|| {
        runtime.recover_product_from(
            RUN,
            rows.to_vec(),
            here.world.db.clone(),
            PolicyAuthority::Runtime,
        )
    })?;
    let digest = RunImage::rows_digest(rows)?;
    let resumed = here.at(|| runtime.recover_product_from_image(RUN, image, rows, digest, &[]))?;
    check_assert_eq!(full, resumed);
    let RuntimeRecoveryProduct::Resumable(mut product) = full else {
        return Err("question pause did not resume".into());
    };
    let original = product.clone();
    // A second application must leave even a store unlike the supplied source intact.
    product.materialize_source_store(&load(find("wait")?.hex)?)?;
    check_assert_eq!(product, original);
    let values = product
        .into_recover_command()
        .restored_store
        .ok_or("no values")?;
    check_assert_eq!(values.symbols.as_slice(), symbols);
    check_assert_eq!(
        values.max_arena_entries,
        u64::from(plan.resource_contract().max_slots)
    );
    Ok(())
}

// Re-seal the same pause so neither a bad digest nor a foreign journal prefix
// can explain rejection. The current header must select that very same key.
#[test]
fn rules_two_and_old_format_images_fall_back_to_complete_replay() -> Check {
    use crate::runtime::{CheckpointRejection, CheckpointReport, CheckpointStartup};
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let story = story(find("question")?)?;
    let (cut, image) = last_image(&story)?;
    let rows = &story.rows[..cut];
    let inputs = story.world.db.run_inputs(RUN)?.ok_or("missing inputs")?;
    let paused = restarted(
        &story.known.recovered.workflow,
        rows,
        &inputs,
        story.world.clock,
    )?;
    let seq = image.covers().last;
    let bytes = image.store()?;
    let mut previous = bytes.clone();
    previous[RULES_AT..RULES_AT + 4].copy_from_slice(&2u32.to_le_bytes());
    let mut legacy = bytes.clone();
    legacy[FORMAT_AT..RULES_AT].copy_from_slice(&0u16.to_le_bytes());
    story.at(|| -> Check {
        let mut report = CheckpointReport::default();
        let on = CheckpointStartup::On {
            max_bytes: image::MAX_IMAGE_BYTES,
        };
        let runtime = &paused.runtime;
        let full = runtime.recover_stored_product_with_checkpoint(
            RUN,
            CheckpointStartup::Off,
            &mut report,
        )?;
        check_condition!(matches!(full, RuntimeRecoveryProduct::Resumable(_)));
        for (mut old, reason) in [
            (previous, ImageRefusal::Rules),
            (legacy, ImageRefusal::Format),
        ] {
            let end = old.len().checked_sub(32).ok_or("short image")?;
            let (sealed, digest) = old.split_at_mut(end);
            digest.copy_from_slice(blake3::hash(sealed).as_bytes());
            check_assert_eq!(RunImage::load(&old).err(), Some(reason.clone()));
            paused.db.put_checkpoint(RUN, seq, &old)?;
            check_assert_eq!(
                runtime.recover_stored_product_with_checkpoint(RUN, on, &mut report)?,
                full
            );
            check_assert_eq!(report.selected, None);
            check_assert_eq!(report.rejected, [CheckpointRejection::Image(reason)]);
        }
        paused.db.put_checkpoint(RUN, seq, &bytes)?;
        check_assert_eq!(
            runtime.recover_stored_product_with_checkpoint(RUN, on, &mut report)?,
            full
        );
        check_assert_eq!(report.selected, Some(seq));
        check_condition!(report.rejected.is_empty());
        check_assert_eq!(paused.db.events_for_run_full(RUN)?, rows);
        Ok(())
    })
}
