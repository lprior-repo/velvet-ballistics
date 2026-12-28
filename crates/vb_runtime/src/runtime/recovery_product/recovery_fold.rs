use super::stored_rows::StoredRunRows;
use super::*;
use crate::recovery::BudgetOriginRows;
use crate::recovery::image::{self, Covered, ImageRefusal};
use crate::recovery::readers::RowReader;
use serde::{Deserialize, Serialize};
use vb_core::StepIdx;
use vb_storage::recovery::complete_scalar::{ReplayImage, RunReplay};
use vb_storage::{EventSeq, JournalEvent};

/// The rows in front of the work of a run. They name what all others are judged against.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct HeadRows {
    read: RowsRead,
    admissions: AdmissionRows,
    origin: BudgetOriginRows,
}

impl RowReader for HeadRows {
    fn push(&mut self, row: &JournalEvent) {
        self.read.push(row);
        self.admissions.push(row);
        self.origin.push(row);
    }
}

/// A digest over the rows so far. Two histories with the same one have the same rows, so an
/// image does not fit a journal that was put back and went on in another way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct RowsDigest([u8; 32]);

impl RowsDigest {
    fn push(&mut self, row: &JournalEvent) -> RuntimeResult<()> {
        let encoded = postcard::to_allocvec(row).map_err(|_| RuntimeError::EncodeFailed)?;
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.0);
        hasher.update(&encoded);
        self.0 = *hasher.finalize().as_bytes();
        Ok(())
    }
}

/// A recovery that stopped behind a row of its run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunImage {
    run: RunId,
    last: EventSeq,
    digest: RowsDigest,
    head: HeadRows,
    rows: StoredRunRows,
    replay: ReplayImage,
    /// The step whose collect writes the next rows bring.
    collecting: Option<StepIdx>,
}

impl RunImage {
    #[must_use]
    pub const fn covers(&self) -> Covered {
        Covered {
            run: self.run,
            last: self.last,
            rows_digest: self.digest.0,
        }
    }

    pub fn store(&self) -> Result<Vec<u8>, ImageRefusal> {
        let body = postcard::to_allocvec(self).map_err(|_| ImageRefusal::Body { part: "body" })?;
        image::seal(&body)
    }

    pub fn load(bytes: &[u8]) -> Result<Self, ImageRefusal> {
        match postcard::take_from_bytes(image::open(bytes)?) {
            Ok((read, [])) => Ok(read),
            _ => Err(ImageRefusal::Body { part: "body" }),
        }
    }
}

/// What the rows of one run are read against, and the inputs it was submitted with.
pub(super) struct RunKnowledge {
    run: RunId,
    admission: crate::admission::RunAdmission,
    workflow_digest: WorkflowDigest,
    origin: Option<u64>,
    pub(super) recovered: RecoveryArtifactWorkflow,
    action_abis: Box<[(vb_core::ActionId, WorkflowDigest)]>,
    inputs: crate::recovery::RecoveredRetainedInputs,
}

impl RunKnowledge {
    fn facts(&self) -> RunFacts<'_> {
        RunFacts {
            run: self.run,
            admission: &self.admission,
            workflow_digest: self.workflow_digest,
            origin: self.origin,
            recovered: &self.recovered,
            action_abis: &self.action_abis,
        }
    }
}

/// A replay and the step whose collect writes come next.
type Replaying<'a> = (RunReplay<'a>, Option<StepIdx>);

/// The recovery of a run, one row at a time.
#[derive(Clone)]
pub(super) struct RecoveryFold<'a> {
    known: &'a RunKnowledge,
    head: HeadRows,
    digest: RuntimeResult<RowsDigest>,
    rows: RunRows,
    /// What the replay refused, once it did.
    replay: RuntimeResult<Replaying<'a>>,
}

fn replay_error(error: &vb_storage::recovery::RecoveryError) -> RuntimeError {
    RuntimeError::Recovery {
        error: error.to_string(),
    }
}

fn only_all_rows(reason: &str) -> RuntimeError {
    RuntimeError::Recovery {
        error: format!("only all rows can tell: {reason}"),
    }
}

impl<'a> RecoveryFold<'a> {
    pub(super) fn new(known: &'a RunKnowledge) -> Self {
        let replay = RunReplay::new(
            &known.recovered.workflow,
            known.inputs.initial_inputs(),
            known.inputs.store_checkpoint().as_ref(),
            known.run,
        );
        Self {
            known,
            head: HeadRows::default(),
            digest: Ok(RowsDigest::default()),
            rows: RunRows::default(),
            replay: replay
                .map(|replay| (replay, None))
                .map_err(|error| replay_error(&error)),
        }
    }

    pub(super) fn push(&mut self, row: &JournalEvent) {
        self.head.push(row);
        if let Ok(digest) = &mut self.digest
            && let Err(error) = digest.push(row)
        {
            self.digest = Err(error);
        }
        self.rows.push(row, &self.known.facts());
        let points = self.rows.retried.take_used();
        if let Ok((replay, collecting)) = &mut self.replay {
            let plan = &self.known.recovered.workflow;
            if let Err(error) = replay_row(plan, replay, collecting, &points, row) {
                self.replay = Err(error);
            }
        }
    }

    /// Nothing when the run does not pause here, or a row was refused.
    pub(super) fn image(&self) -> Option<RunImage> {
        let (replay, collecting) = self.replay.as_ref().ok()?;
        let replay = replay.image()?;
        if self.rows.ending.is_over() || self.head.origin.recover(self.known.run, &self.known.admission).is_err() {
            return None;
        }
        Some(RunImage {
            run: self.known.run,
            last: self.rows.counts.summary().last_seq,
            digest: *self.digest.as_ref().ok()?,
            head: self.head.clone(),
            rows: self.rows.stored()?,
            replay,
            collecting: *collecting,
        })
    }

    pub(super) fn from_image(known: &'a RunKnowledge, image: RunImage) -> Result<Self, ImageRefusal> {
        let named = image.head.evidence().ok();
        let fits = named.is_some_and(|named| {
            named.workflow_digest == known.workflow_digest && named.admission == known.admission
        });
        if !fits {
            return Err(ImageRefusal::Plan);
        }
        let replay = RunReplay::from_image(&known.recovered.workflow, image.replay)
            .map_err(|_| ImageRefusal::Body { part: "replay" })?;
        let rows =
            RunRows::from_stored(image.rows).ok_or(ImageRefusal::Body { part: "readers" })?;
        Ok(Self {
            known,
            head: image.head,
            digest: Ok(image.digest),
            rows,
            replay: Ok((replay, image.collecting)),
        })
    }

    /// The run as a journal that ends here leaves it. An error only says that a stored
    /// recovery cannot tell: a recovery from all rows then decides.
    pub(super) fn product(&self, runtime: &Runtime) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let known = self.known;
        let mut prefix = self.head.evidence()?;
        let origin = self.head.origin.recover(known.run, &prefix.admission)?;
        if self.rows.ending.is_over() {
            return Err(only_all_rows("the run is over"));
        }
        prefix.run_started_millis = crate::recovery::validate_recovered_lifetime_at_wall_clock(
            Some(&prefix.admission),
            origin,
        )?;
        runtime
            .shard_for(known.run)?
            .validate_secret_presence(&known.recovered.workflow)?;
        runtime.product_from_rows(
            known.run,
            prefix,
            self.rows.clone(),
            &known.recovered,
            known.inputs.clone(),
            Some(self.evidence()),
        )
    }

    fn evidence(&self) -> RuntimeResult<RecoveredSeedEvidence> {
        let (replay, _) = self.replay.as_ref().map_err(Clone::clone)?;
        if replay.ends_undecided() {
            return Err(only_all_rows("the rows end in a decision"));
        }
        let (frame, store) = replay.finish().map_err(|error| replay_error(&error))?;
        let seed = vb_storage::recovery::replayed_seed(
            &self.known.recovered.workflow,
            &frame,
            self.rows.counts.summary(),
            self.rows.pending_actions.pending(),
        )
        .map_err(|error| replay_error(&error))?;
        Ok(RecoveredSeedEvidence::replayed(
            seed,
            frame,
            Some(store.checkpoint_v1()),
        ))
    }
}

fn replay_row(
    plan: &CompiledWorkflow,
    replay: &mut RunReplay<'_>,
    collecting: &mut Option<StepIdx>,
    points: &[vb_storage::recovery::complete_scalar::RetryRewindPoint],
    row: &JournalEvent,
) -> RuntimeResult<()> {
    for point in points {
        replay.grant(point).map_err(|error| replay_error(&error))?;
    }
    replay.push(row).map_err(|error| replay_error(&error))?;
    let snapshots = replay.take_collect_snapshots();
    *collecting = compare_replayed_collect(plan, *collecting, row, &snapshots)?;
    Ok(())
}

impl HeadRows {
    /// The evidence that a recovery from all rows takes from their head. No rows come with it.
    fn evidence(&self) -> RuntimeResult<RecoveryPrefixEvidence> {
        let workflow_digest = self.read.workflow()?;
        let next_seq = self.read.next_seq()?;
        let admission =
            self.admissions
                .admission()
                .ok_or(RuntimeError::RecoveryCannotResume {
                    reason: String::from("admission_missing"),
                })?;
        Ok(RecoveryPrefixEvidence {
            events: Vec::new(),
            admissions: self.admissions.clone(),
            admission,
            workflow_digest,
            next_seq,
            run_started_millis: None,
            timer_rows_replayed: false,
        })
    }
}

impl Runtime {
    /// What the rows at the head of a run name, checked as a recovery checks it.
    pub(super) fn run_knowledge(&self, run: RunId, head: &HeadRows) -> RuntimeResult<RunKnowledge> {
        let journal = self.recovery_storage_journal()?;
        let prefix = head.evidence()?;
        let recovered = self.load_recovery_artifact_and_workflow(
            std::sync::Arc::clone(&journal),
            prefix.admission.artifact_digest(),
            self.policy,
        )?;
        Self::validate_recovery_admission(run, self.policy, &prefix, &recovered)?;
        let origin = head.origin.recover(run, &prefix.admission)?;
        let inputs = terminal_inputs(&journal, run, &prefix, &recovered)?;
        Ok(RunKnowledge {
            run,
            origin,
            action_abis: action_abis(&recovered)?,
            workflow_digest: prefix.workflow_digest,
            admission: prefix.admission,
            recovered,
            inputs,
        })
    }

    /// Replays the rows of a run from its first one. Returns nothing when the run does not
    /// pause behind the last of them.
    pub fn image_of_rows(
        &self,
        run: RunId,
        rows: &[JournalEvent],
    ) -> RuntimeResult<Option<RunImage>> {
        let known = self.run_knowledge(run, &read(HeadRows::default(), rows))?;
        let mut fold = RecoveryFold::new(&known);
        for row in rows {
            fold.push(row);
        }
        Ok(fold.image())
    }

    /// Recovers a run from an image and the rows behind it. A refusal says nothing about the
    /// run: only its rows do.
    pub fn recover_product_from_image(
        &self,
        run: RunId,
        image: RunImage,
        behind: &[JournalEvent],
    ) -> RuntimeResult<crate::recovery::RuntimeRecoveryProduct> {
        let refused = |refusal: ImageRefusal| RuntimeError::Recovery {
            error: refusal.to_string(),
        };
        if image.run != run {
            return Err(refused(ImageRefusal::Run {
                expected: run,
                found: image.run,
            }));
        }
        let known = self.run_knowledge(run, &image.head)?;
        let mut fold = RecoveryFold::from_image(&known, image).map_err(refused)?;
        for row in behind {
            fold.push(row);
        }
        fold.product(self)
    }
}
