//! Differential recovery on a strict journal. Up to six input bytes supply the
//! owned list. The control byte chooses a pause and how far to continue.
#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects)]

use std::{num::NonZeroUsize, sync::Arc};
use vb_core::{CompiledWorkflow, RunId, RuntimePolicy};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::recovery::RuntimeRecoveryProduct;
use vb_runtime::runtime::{
    CheckpointRejection, CheckpointReport, CheckpointStartup, RunImage, Runtime,
};
use vb_runtime::shard::ShardConfig;
use vb_storage::{FjallJournal, JournalEvent};

type Check<T> = Result<T, Box<dyn std::error::Error>>;

fn plan(values: &[u8]) -> Check<CompiledWorkflow> {
    // Owned replay materializes the store on both paths, so the entire product
    // can be compared without normalizing implicit source values.
    let source = format!(
        r#"version: velvet-ballistics/v1
name: checkpoint_replay
when: {{manual: {{}}}}
vars: {{items: {values:?}}}
steps:
  - id: seed
    set: {{output: seed, value: '42'}}
  - id: lanes
    for_each:
      variable: entry
      input: '$vars.items'
      at_once: 2
      steps:
        - id: copy
          set: {{output: copy, value: '$entry'}}
        - id: more
          set: {{output: more, value: '$step.copy + 1'}}
  - id: after
    set: {{output: after, value: '$step.seed'}}
  - id: done
    finish: {{result: '$step.lanes'}}
"#
    );
    vb_compile::compile_workflow(source.as_bytes()).map_err(|e| format!("{e:?}").into())
}

fn start(db: &Arc<FjallJournal>, run: RunId, workflow: CompiledWorkflow) -> Check<Runtime> {
    vb_storage::submit_artifact_with_contracts(db, &workflow, RuntimePolicy::Strict, &[])?;
    let config = ShardConfig {
        step_budget_per_tick: 1,
        ..ShardConfig::default()
    };
    let journal = StorageRuntimeJournal::shared_strict(db.clone());
    let runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    runtime.submit_direct(run, workflow)?;
    Ok(runtime)
}

struct Restart<'a> {
    runtime: &'a Runtime,
    db: &'a FjallJournal,
    run: RunId,
    head: &'a [JournalEvent],
    tail: &'a [JournalEvent],
}

fn flip(bytes: &mut [u8], offset: usize) -> Check<()> {
    let at = offset
        .checked_rem(bytes.len())
        .ok_or("empty mutation input")?;
    let byte = bytes.get_mut(at).ok_or("invalid mutation position")?;
    *byte ^= 1;
    Ok(())
}

fn ensure(condition: bool, message: std::fmt::Arguments<'_>) -> Check<()> {
    if condition {
        Ok(())
    } else {
        Err(message.to_string().into())
    }
}

impl Restart<'_> {
    fn startup(
        &self,
        full: &RuntimeRecoveryProduct,
        mode: CheckpointStartup,
    ) -> Check<CheckpointReport> {
        let mut report = CheckpointReport::default();
        let product =
            self.runtime
                .recover_stored_product_with_checkpoint(self.run, mode, &mut report)?;
        ensure(
            &product == full,
            format_args!("checkpoint recovery mismatch: {product:?} != {full:?}"),
        )?;
        Ok(report)
    }

    fn compare(&self, mut bytes: Vec<u8>, offset: usize) -> Check<()> {
        let full = self.runtime.recover_product(self.run)?;
        ensure(
            full.is_resumable(),
            format_args!("expected a live pause: {full:?}"),
        )?;
        let image = RunImage::load(&bytes)?;
        let key = image.covers().last;
        let max_bytes = bytes.len();
        let on = CheckpointStartup::On { max_bytes };
        self.db.put_checkpoint(self.run, key, &bytes)?;
        let accepted = self.startup(&full, on)?;
        ensure(
            accepted.selected == Some(key),
            format_args!(
                "accepted checkpoint mismatch: {:?} != {:?}",
                accepted.selected,
                Some(key)
            ),
        )?;
        ensure(
            accepted.rejected.is_empty(),
            format_args!("unexpected checkpoint rejections: {:?}", accepted.rejected),
        )?;
        let shadow = self.startup(&full, CheckpointStartup::Shadow { max_bytes })?;
        ensure(
            shadow.selected == Some(key),
            format_args!(
                "shadow checkpoint mismatch: {:?} != {:?}",
                shadow.selected,
                Some(key)
            ),
        )?;
        ensure(
            shadow.shadow_match == Some(true),
            format_args!("shadow match mismatch: {:?}", shadow.shadow_match),
        )?;
        flip(&mut bytes, offset)?;
        let refusal = RunImage::load(&bytes)
            .err()
            .ok_or("damaged image decoded")?;
        self.db.put_checkpoint(self.run, key, &bytes)?;
        let rejected = self.startup(&full, on)?;
        ensure(
            rejected.selected.is_none(),
            format_args!(
                "damaged checkpoint unexpectedly selected: {:?}",
                rejected.selected
            ),
        )?;
        ensure(
            rejected.rejected == [CheckpointRejection::Image(refusal)],
            format_args!("unexpected rejection list: {:?}", rejected.rejected),
        )?;
        let mut digest = RunImage::rows_digest(self.head)?;
        flip(&mut digest, offset)?;
        ensure(
            self.runtime
                .recover_product_from_image(self.run, image, self.head, digest, self.tail)
                .is_err(),
            format_args!("corrupted digest unexpectedly recovered"),
        )?;
        Ok(())
    }
}

fn pauses(control: u8) -> (usize, usize) {
    match control & 7 {
        0 => (1, 1),
        1 => (2, 2),
        2 | 6 => (1, 2),
        4 => (1, 3),
        _ => (2, 3),
    }
}

fn exercise(control: u8, values: &[u8]) -> Check<()> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let run = RunId::new(u64::from(control) | 0x100);
    let mut runtime = start(&db, run, plan(values)?)?;
    let (cut, end) = pauses(control);
    for _ in 0..cut {
        runtime.tick_all()?;
    }
    let head = db.events_for_run_full(run)?;
    let image = runtime
        .image_of_rows(run, &head)?
        .ok_or("missing pause image")?;
    let bytes = image.store()?;
    for _ in cut..end {
        runtime.tick_all()?;
    }
    let rows = db.events_for_run_full(run)?;
    let tail = rows
        .strip_prefix(head.as_slice())
        .ok_or("journal prefix changed")?;
    ensure(
        tail.is_empty() == (end == cut),
        format_args!(
            "tail emptiness mismatch: empty={} end={end} cut={cut}",
            tail.is_empty()
        ),
    )?;
    let first = values.first().ok_or("empty list")?;
    let offset = usize::from(u16::from_le_bytes([control, *first]));
    Restart {
        runtime: &runtime,
        db: &db,
        run,
        head: &head,
        tail,
    }
    .compare(bytes, offset)
}

pub fn fuzz_checkpoint_replay(data: &[u8]) {
    let (control, rest) = data.split_first().unwrap_or((&0, &[]));
    let rest = if rest.is_empty() { &[0, 1] } else { rest };
    let values = rest.get(..6).unwrap_or(rest);
    let result = exercise(*control, values);
    assert!(result.is_ok(), "checkpoint replay: {result:?}");
}
