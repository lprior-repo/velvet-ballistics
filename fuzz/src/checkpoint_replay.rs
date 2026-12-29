//! Differential recovery on a strict journal. Up to six input bytes supply the
//! owned list. The control byte chooses a pause and how far to continue.
#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects)]

use std::{num::NonZeroUsize, sync::Arc};
use vb_core::{CompiledWorkflow, RunId, RuntimePolicy};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::recovery::RuntimeRecoveryProduct;
use vb_runtime::runtime::{RunImage, Runtime};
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

impl Restart<'_> {
    // Selection belongs to the harness until startup consumes images. Record the
    // path so falling back unconditionally cannot satisfy the differential check.
    fn recover(&self, bytes: &[u8], digest: [u8; 32]) -> Check<(bool, RuntimeRecoveryProduct)> {
        if let Ok(image) = RunImage::load(bytes)
            && let Ok(product) = self
                .runtime
                .recover_product_from_image(self.run, image, self.head, digest, self.tail)
        {
            return Ok((true, product));
        }
        Ok((false, self.runtime.recover_product(self.run)?))
    }

    fn compare(&self, mut bytes: Vec<u8>, offset: usize) -> Check<()> {
        let full = self.runtime.recover_product(self.run)?;
        assert!(full.is_resumable(), "expected a live pause: {full:?}");
        let mut digest = RunImage::rows_digest(self.head)?;
        assert_eq!(self.recover(&bytes, digest)?, (true, full.clone()));
        flip(&mut bytes, offset)?;
        assert!(RunImage::load(&bytes).is_err());
        assert_eq!(self.recover(&bytes, digest)?, (false, full.clone()));
        flip(&mut bytes, offset)?;
        flip(&mut digest, offset)?;
        assert_eq!(self.recover(&bytes, digest)?, (false, full));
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
    assert_eq!(tail.is_empty(), end == cut);
    let first = values.first().ok_or("empty list")?;
    let offset = usize::from(u16::from_le_bytes([control, *first]));
    Restart {
        runtime: &runtime,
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
