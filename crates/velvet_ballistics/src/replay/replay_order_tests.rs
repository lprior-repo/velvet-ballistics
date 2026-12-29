use std::num::NonZeroUsize;
use std::sync::Arc;

use vb_core::action::{
    ActionContract, ActionName, ActionOutputReady, ActionTicket, Idempotency, RetrySafety,
    SideEffect,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, control_successors, node,
};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::recovery::{ActionReplayTracker, RecoveryError, recover_run_for_plan};
use vb_storage::{EventSeq, FjallJournal, JournalEvent, RunHeaderRecord, RunInputsRecord};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// `repeat` with one body step. Its plan is the graph the TLA+ model
/// `specs/tla/ReplayOrder.tla` names: one back edge 4 -> 2.
const REPEAT: &str = "version: velvet-ballistics/v1\nname: replay_repeat\nwhen: {manual: {}}\nsteps:\n  - id: first\n    set: {output: answer, value: '42'}\n  - id: bounded_repeat\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: body\n          set: {output: body_result, value: '7'}\n  - id: done\n    finish: {result: answer}\n";

const PLAIN: &str = "version: velvet-ballistics/v1\nname: replay_plain\nwhen: {manual: {}}\nsteps:\n  - id: first\n    set: {output: answer, value: '42'}\n  - id: done\n    finish: {result: answer}\n";

const FOR_EACH: &str = "version: velvet-ballistics/v1\nname: replay_for_each\nwhen: {manual: {}}\nvars:\n  items: [1, 2, 3]\nsteps:\n  - id: seed\n    set: {output: base, value: '1'}\n  - id: outer\n    for_each:\n      input: '$vars.items'\n      variable: entry\n      steps:\n        - id: leaf\n          set: {output: picked, value: '$entry'}\n  - id: done\n    finish: {result: base}\n";

const FOR_EACH_PARALLEL: &str = "version: velvet-ballistics/v1\nname: replay_for_each_parallel\nwhen: {manual: {}}\nvars:\n  items: [1, 2, 3]\nsteps:\n  - id: seed\n    set: {output: base, value: '1'}\n  - id: outer\n    for_each:\n      input: '$vars.items'\n      variable: entry\n      at_once: 2\n      steps:\n        - id: leaf\n          set: {output: picked, value: '$entry'}\n  - id: done\n    finish: {result: base}\n";

const REDUCE: &str = "version: velvet-ballistics/v1\nname: replay_reduce\nwhen: {manual: {}}\nvars:\n  items: [1, 2, 3]\nsteps:\n  - id: sum\n    reduce:\n      variable: accumulator\n      input: '$vars.items'\n      initial: '0'\n      steps:\n        - id: increment\n          set: {output: local_accumulator, value: '$accumulator + 1'}\n  - id: done\n    finish: {result: '$sum'}\n";

const COLLECT: &str = "version: velvet-ballistics/v1\nname: replay_collect\nwhen: {manual: {}}\nvars:\n  items: [1, 2, 3]\nsteps:\n  - id: grab\n    collect:\n      variable: batch\n      source: '$vars.items'\n      pages: 3\n      items: 3\n      steps:\n        - id: first\n          set: {output: copied, value: '$batch'}\n  - id: done\n    finish: {result: '$grab'}\n";

const TOGETHER: &str = "version: velvet-ballistics/v1\nname: replay_together\nwhen: {manual: {}}\nsteps:\n  - id: seed\n    set: {output: base, value: '1'}\n  - id: par\n    together:\n      branches:\n        - label: a\n          steps:\n            - id: a1\n              set: {output: av, value: '2'}\n            - id: a2\n              set: {output: aw, value: '4'}\n        - label: b\n          steps:\n            - id: b1\n              set: {output: bv, value: '3'}\n            - id: b2\n              set: {output: bw, value: '5'}\n  - id: done\n    finish: {result: base}\n";

const CHOOSE: &str = "version: velvet-ballistics/v1\nname: replay_choose\nwhen: {manual: {}}\nsteps:\n  - id: seed\n    set: {output: base, value: '1'}\n  - id: route\n    choose:\n      branches:\n        - when: \"$base == 1\"\n          steps:\n            - id: taken\n              set: {output: branch_value, value: '7'}\n      otherwise: done\n  - id: done\n    finish: {result: base}\n";

fn compile(source: &str) -> TestResult<CompiledWorkflow> {
    vb_compile::compile_workflow(source.as_bytes()).map_err(|e| format!("{e:?}").into())
}

fn open(dir: &std::path::Path) -> TestResult<Arc<FjallJournal>> {
    Ok(Arc::new(FjallJournal::open(dir.join("journal"), None)?))
}

/// Runs a compiled workflow the way `velvet-ballistics run` does, to its
/// terminal state, and returns the journal it wrote.
fn finished_run(source: &str) -> TestResult<(tempfile::TempDir, Arc<FjallJournal>, RunId)> {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let workflow = compile(source)?;
    vb_storage::submit_artifact(&journal, &workflow, RuntimePolicy::Strict)?;
    let run = RunId::new(1);
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_journaled(journal.clone()),
    )
    .map_err(|e| e.to_string())?;
    runtime
        .submit_compiled_with_inputs(run, workflow, Box::new([]))
        .map_err(|e| e.to_string())?;
    runtime.tick_all().map_err(|e| e.to_string())?;
    if !journal
        .events_for_run(run)?
        .iter()
        .any(|event| matches!(event, JournalEvent::RunFinished { .. }))
    {
        return Err("run did not reach RunFinished".into());
    }
    Ok((dir, journal, run))
}

fn action_workflow() -> TestResult<CompiledWorkflow> {
    let do_node = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("replay-action"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::I64,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let bytes = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn action_contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("replay-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

/// A finished run whose single action step completed through the runtime.
fn finished_action_run() -> TestResult<(tempfile::TempDir, Arc<FjallJournal>, RunId)> {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let workflow = action_workflow()?;
    let contracts = Box::<[ActionContract]>::from([action_contract()?]);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let run = RunId::new(2);
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_journaled(journal.clone()),
    )
    .map_err(|e| e.to_string())?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(5))]),
            CapabilitySet::empty(),
            contracts,
        )
        .map_err(|e| e.to_string())?;
    runtime.tick_all().map_err(|e| e.to_string())?;
    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("no pending action ticket")?;
    runtime
        .complete_action_with_output(
            ticket,
            ActionOutputReady {
                output_slot: SlotIdx::new(1),
                value: SlotValue::I64(6),
                taint: Taint::Clean,
                encoded_len: 2,
            },
        )
        .map_err(|e| e.to_string())?;
    runtime.tick_all().map_err(|e| e.to_string())?;
    Ok((dir, journal, run))
}

/// `repeat` whose body holds the one action. A run of it schedules the same
/// action step on each pass, so replay must read the plan's back edge rather
/// than refuse the second schedule as an action that is already resolved.
const REPEAT_ACTION: &str = "version: velvet-ballistics/v1\nname: replay_repeat_action\nwhen: {manual: {}}\nsteps:\n  - id: first\n    set: {output: seed, value: '1'}\n  - id: bounded_repeat\n    repeat:\n      max_attempts: 2\n      steps:\n        - id: act\n          do: {action: '0', input: '$step.first'}\n  - id: done\n    finish: {result: seed}\n";

/// Drives a repeat-with-action run to its end, serving the action each time it
/// is scheduled, and returns the journal it wrote.
fn finished_repeat_action_run() -> TestResult<(tempfile::TempDir, Arc<FjallJournal>, RunId)> {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let workflow = compile(REPEAT_ACTION)?;
    let action = (0..workflow.node_count())
        .filter_map(|index| workflow.node(StepIdx::new(index)))
        .find(|node| matches!(node.kind, CompiledNodeKind::Do { .. }))
        .ok_or("no compiled repeat action")?;
    let step = u64::from(action.id.get());
    let output_slot = action
        .output
        .slot()
        .ok_or("repeat action discards output")?;
    let contracts = Box::<[ActionContract]>::from([action_contract()?]);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let run = RunId::new(21);
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_journaled(journal.clone()),
    )
    .map_err(|e| e.to_string())?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::default(),
            CapabilitySet::empty(),
            contracts,
        )
        .map_err(|e| e.to_string())?;
    runtime.tick_all().map_err(|e| e.to_string())?;
    for _ in 0..2 {
        let ticket = runtime
            .lookup_pending_action_ticket(run, step)
            .ok_or("missing repeat action ticket")?;
        runtime
            .complete_action_from_ipc(
                ticket,
                ActionOutputReady {
                    output_slot,
                    value: SlotValue::I64(6),
                    taint: Taint::Clean,
                    encoded_len: 2,
                },
            )
            .map_err(|e| e.to_string())?;
        runtime.tick_all().map_err(|e| e.to_string())?;
    }
    if runtime.lookup_pending_action_ticket(run, step).is_some() {
        return Err("repeat exceeded its two-action limit".into());
    }
    if !journal
        .events_for_run(run)?
        .iter()
        .any(|event| matches!(event, JournalEvent::RunFinished { .. }))
    {
        return Err("run did not reach RunFinished".into());
    }
    Ok((dir, journal, run))
}

#[test]
fn a_loop_that_reaches_its_action_twice_replays_through_the_plan() -> TestResult {
    let (_dir, journal, run) = finished_repeat_action_run()?;
    let recovered = replay(&journal, run).map_err(|e| e.to_string())?;
    if recovered == 0 {
        return Err("loop action replay recovered no events".into());
    }
    Ok(())
}

fn replay(journal: &FjallJournal, run: RunId) -> Result<usize, RecoveryError> {
    let mut tracker = ActionReplayTracker::new();
    recover_run_for_plan(journal, run, &mut tracker).map(|events| events.len())
}

#[test]
fn healthy_finished_runs_of_every_control_primitive_replay_clean() -> TestResult {
    for source in [
        PLAIN,
        REPEAT,
        FOR_EACH,
        FOR_EACH_PARALLEL,
        REDUCE,
        COLLECT,
        TOGETHER,
        CHOOSE,
    ] {
        let (_dir, journal, run) = finished_run(source)?;
        let recovered = replay(&journal, run).map_err(|e| format!("{source}: {e}"))?;
        if recovered == 0 {
            return Err("replay recovered no events".into());
        }
    }
    Ok(())
}

#[test]
fn healthy_finished_action_run_replays_with_its_artifact_digests() -> TestResult {
    let (_dir, journal, run) = finished_action_run()?;
    let recovered = replay(&journal, run).map_err(|e| e.to_string())?;
    if recovered == 0 {
        return Err("action replay recovered no events".into());
    }
    Ok(())
}

/// The plan's successor table, as `specs/tla/ReplayOrder.tla` states it.
#[test]
fn repeat_plan_successors_match_the_model() -> TestResult {
    let plan = compile(REPEAT)?;
    let expected: [&[u16]; 7] = [&[1], &[2, 5], &[3], &[4], &[2, 5], &[6], &[]];
    for (step, want) in expected.iter().enumerate() {
        let mut got: Vec<u16> = control_successors(&plan, StepIdx::new(u16::try_from(step)?))
            .into_iter()
            .map(StepIdx::get)
            .collect();
        got.sort_unstable();
        got.dedup();
        if got != *want {
            return Err(format!("step {step}: plan successors {got:?}, model {want:?}").into());
        }
    }
    Ok(())
}

fn parse_row(row: &str) -> TestResult<(Vec<u16>, bool)> {
    let (digits, accepted) = row.split_once('|').ok_or("row without separator")?;
    let steps = digits
        .chars()
        .map(|c| {
            c.to_digit(10)
                .and_then(|d| u16::try_from(d).ok())
                .ok_or("non-digit step")
        })
        .collect::<Result<Vec<u16>, _>>()?;
    let accepted = match accepted {
        "1" => true,
        "0" => false,
        _ => return Err("row verdict must be 0 or 1".into()),
    };
    Ok((steps, accepted))
}

fn started_events(run: RunId, steps: &[u16]) -> Vec<JournalEvent> {
    (0_u64..)
        .zip(steps)
        .map(|(index, step)| JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(index),
            step: StepIdx::new(*step),
            attempt: 1,
        })
        .collect()
}

/// Every history the TLC run of `specs/tla/ReplayOrder.tla` enumerated, judged
/// by the production replay on the compiled repeat plan.
#[test]
fn replay_accepts_exactly_the_histories_the_repeat_plan_produces() -> TestResult {
    let plan = compile(REPEAT)?;
    let fixture = include_str!("../../tests/fixtures/replay_order.txt");
    let run = RunId::new(9);
    let mut rows = 0usize;
    for row in fixture.lines() {
        let (steps, accepted) = parse_row(row)?;
        let events = started_events(run, &steps);
        let mut tracker = ActionReplayTracker::new();
        let verdict =
            vb_storage::recovery::replay_events_for_plan(&events, &mut tracker, &plan, &[]).is_ok();
        if verdict != accepted {
            return Err(format!("row {row}: replay accepted={verdict}, model={accepted}").into());
        }
        rows = rows.saturating_add(1);
    }
    if rows != 4180 {
        return Err(format!("expected 4180 TLC rows, read {rows}").into());
    }
    journal_edges::check_control_extensions(&plan, fixture)
}

mod journal_edges;

/// The rule this replaces refuses the legal back edge 4 -> 2 of the same
/// fixture. If it ever agrees on every row, the fixture no longer exercises
/// the loop.
#[test]
fn fixture_distinguishes_the_monotone_rule_from_the_plan() -> TestResult {
    let plan = compile(REPEAT)?;
    let fixture = include_str!("../../tests/fixtures/replay_order.txt");
    let mut disagreements = 0usize;
    for row in fixture.lines() {
        let (steps, accepted) = parse_row(row)?;
        let events = started_events(RunId::new(9), &steps);
        let mut tracker = ActionReplayTracker::new();
        let monotone = vb_storage::recovery::replay_events(&events, &mut tracker, &[]).is_ok();
        let mut tracker = ActionReplayTracker::new();
        let planned =
            vb_storage::recovery::replay_events_for_plan(&events, &mut tracker, &plan, &[]).is_ok();
        if monotone != planned {
            disagreements = disagreements.saturating_add(1);
        }
        if planned != accepted {
            return Err(format!("row {row} disagrees with the model").into());
        }
    }
    if disagreements == 0 {
        return Err("monotone rule agrees on every fixture row".into());
    }
    if !fixture.lines().any(|row| row == "01234234|1") {
        return Err("no fixture row runs the repeat body twice".into());
    }
    Ok(())
}

/// Seeds a run with a committed artifact and no runtime, the way a crashed
/// submission leaves it, then appends rows so tests control the history.
fn seeded_run(
    journal: &FjallJournal,
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
    run: RunId,
) -> TestResult {
    let artifact = vb_storage::admission::prepare_compiled_artifact(
        workflow,
        RuntimePolicy::Strict,
        contracts,
    )?;
    let source = vb_storage::WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(b"seeded").into()),
        source: b"seeded".to_vec(),
    };
    let inputs = RunInputsRecord::new(
        run,
        artifact.digest,
        source.digest,
        workflow,
        seeded_inputs(workflow),
    )?;
    let header = RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: 123,
    };
    let submission = vb_storage::RunSubmission::new(source, artifact, inputs, header)?;
    journal.commit_run_submission(&submission, RuntimePolicy::Strict)?;
    Ok(())
}

fn append_steps(journal: &FjallJournal, run: RunId, steps: &[u16]) -> TestResult {
    let first = u64::try_from(journal.events_for_run_full(run)?.len())?;
    for (offset, step) in steps.iter().enumerate() {
        journal.append_strict(&JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(first.saturating_add(u64::try_from(offset)?)),
            step: StepIdx::new(*step),
            attempt: 1,
        })?;
    }
    Ok(())
}

fn corrupt_repeat_run(steps: &[u16]) -> TestResult<(tempfile::TempDir, Arc<FjallJournal>, RunId)> {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let run = RunId::new(3);
    seeded_run(&journal, &compile(REPEAT)?, &[], run)?;
    append_steps(&journal, run, steps)?;
    Ok((dir, journal, run))
}

#[test]
fn a_legal_repeat_history_replays_and_back_edges_are_judged_by_the_plan() -> TestResult {
    let (_dir, journal, run) = corrupt_repeat_run(&[0, 1, 2, 3, 4, 2, 3, 4, 5, 6])?;
    replay(&journal, run).map_err(|e| e.to_string())?;
    Ok(())
}

fn planless_run(
    input_digest: vb_storage::RunInputBinding,
) -> TestResult<(tempfile::TempDir, Arc<FjallJournal>, RunId)> {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let run = RunId::new(1);
    let workflow = WorkflowDigest::from_bytes([0x52; 32]);
    journal.append_strict_batch(&[
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::RunAdmission {
            input_digest,
            run,
            seq: EventSeq::new(1),
            artifact_digest: workflow,
            policy_pin: vb_storage::RunPolicyPin::Unverified,
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ])?;
    Ok((dir, journal, run))
}

#[test]
fn a_run_from_before_plans_were_stored_still_replays() -> TestResult {
    let (_dir, journal, run) = planless_run(vb_storage::RunInputBinding::LegacyUnbound)?;
    check_assert_eq!(replay(&journal, run)?, 3);
    Ok(())
}

#[test]
fn a_bound_run_whose_plan_is_gone_is_refused() -> TestResult {
    let bound = vb_storage::RunInputBinding::Digest(WorkflowDigest::from_bytes([7; 32]));
    let (_dir, journal, run) = planless_run(bound)?;
    check_condition!(matches!(
        replay(&journal, run),
        Err(RecoveryError::NoRecoveryData { .. })
    ));
    Ok(())
}

#[test]
fn a_missing_row_inside_a_loop_is_refused_as_divergence() -> TestResult {
    // The row for step 3 is gone, so 2 -> 4 is not a control edge.
    let (_dir, journal, run) = corrupt_repeat_run(&[0, 1, 2, 4, 2, 3, 4, 5, 6])?;
    expect_divergence(&journal, run, "step 4 is not a control successor of step 2")
}

#[test]
fn swapped_rows_are_refused_as_divergence() -> TestResult {
    // Rows 2 and 3 swapped: 1 -> 3 is not an edge of the plan.
    let (_dir, journal, run) = corrupt_repeat_run(&[0, 1, 3, 2, 4, 5, 6])?;
    expect_divergence(&journal, run, "step 3 is not a control successor of step 1")
}

#[test]
fn a_jump_along_a_missing_edge_is_refused_as_divergence() -> TestResult {
    // 4 -> 6 skips the loop exit 4 -> 5 -> 6.
    let (_dir, journal, run) = corrupt_repeat_run(&[0, 1, 2, 3, 4, 6])?;
    expect_divergence(&journal, run, "step 6 is not a control successor of step 4")
}

#[test]
fn a_backward_jump_without_an_edge_keeps_the_original_wording() -> TestResult {
    // 4 -> 1 is a backward move with no edge.
    let (_dir, journal, run) = corrupt_repeat_run(&[0, 1, 2, 3, 4, 1])?;
    expect_divergence(&journal, run, "step 1 executed before previous step 4")
}

fn expect_divergence(journal: &FjallJournal, run: RunId, detail: &str) -> TestResult {
    match replay(journal, run) {
        Err(RecoveryError::ReplayDivergence { detail: found, .. }) if found == detail => Ok(()),
        other => Err(format!("expected divergence `{detail}`, got {other:?}").into()),
    }
}

#[test]
fn a_wrong_action_abi_digest_is_refused_with_the_exit_eight_class() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = open(dir.path())?;
    let run = RunId::new(4);
    let contracts = [action_contract()?];
    seeded_run(&journal, &action_workflow()?, &contracts, run)?;
    let base = u64::try_from(journal.events_for_run_full(run)?.len())?;
    journal.append_strict(&JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(base),
        step: StepIdx::ZERO,
        attempt: 1,
    })?;
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::new(1),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_action_idempotency_key(
            run,
            1,
            SeqNo::new(1),
            ActionId::new(0),
        ),
        capacity: 1,
        fencing_token: 1,
    };
    journal.append_strict(&JournalEvent::ActionScheduledTicket {
        run,
        seq: EventSeq::new(base.saturating_add(1)),
        ticket,
        input: SlotIdx::ZERO,
        output: SlotIdx::new(1),
        action_abi_digest: WorkflowDigest::from_bytes([0xEE; 32]),
    })?;
    match replay(&journal, run) {
        Err(RecoveryError::ActionAbiMismatch { action_id }) if action_id == ActionId::new(0) => {
            Ok(())
        }
        other => Err(format!("expected ActionAbiMismatch, got {other:?}").into()),
    }
}

fn seeded_inputs(workflow: &CompiledWorkflow) -> Box<[(SlotIdx, SlotValue)]> {
    if workflow.input_slots().is_empty() {
        Box::default()
    } else {
        Box::from([(SlotIdx::ZERO, SlotValue::I64(5))])
    }
}

mod repeat_action_model;
