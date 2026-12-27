#![forbid(unsafe_code)]
#![cfg(kani)]

use kani_support::fixed_random_state;
use std::mem::ManuallyDrop;
use std::num::NonZeroUsize;
use std::time::Instant;

use vb_core::ids::RunId;
use vb_core::ids::SlotIdx;
use vb_core::value::SlotValue;

use crate::error::RuntimeError;
use crate::runtime::Runtime;
use crate::shard::timer_wheel::TimerEntry;
use crate::shard::{AskAnswer, AskTicket, PendingTimerKind, Shard, ShardConfig};
use vb_core::ids::StepIdx;
use vb_core::value::Taint;

// Selecting the artifact backend reaches Fjall's crossbeam_epoch::HANDLE
// thread-local during Kani code generation (#5101), even with a volatile
// journal. Inject the relaxed in-memory store directly into the real shard
// constructor. These routing checks never load an artifact or drive a run.
fn build_in_memory_shard(
    config: ShardConfig,
    journal: crate::journal::SharedRuntimeJournal,
    quota: crate::quota::SharedQuotaLedger,
) -> crate::RuntimeResult<Shard> {
    assert!(matches!(config.policy, vb_core::RuntimePolicy::Relaxed));
    Shard::new_with_shared_quota(
        config,
        journal,
        crate::admission::AlwaysPresentArtifactStore::shared(),
        quota,
    )
}

// Enqueue also compiles the Fjall-backed activation preflight (#5101).
// These fixtures only cancel, answer or fire a timer. Fail the proof if
// any of them reaches the unrelated ActivateOwnedSubmission arm.
fn reject_owned_activation(
    _: &Shard,
    _: RunId,
    _: vb_core::WorkflowDigest,
) -> crate::RuntimeResult<crate::shard::lifecycle::owned_activation::VerifiedOwnedQueueDepth> {
    panic!("unexpected owned activation during routing")
}

// Exercise single and multiple shards, including non-power-of-two routing.
// No command is queued before a lookup. One queue slot suffices for the
// single cancellation used to observe where a previously unseen run lands.
// Retain the runtime and its results through proof exit. These checks cover
// routing, excluding recursive destruction of command queues and errors.
// Eight iterations allow four shard visits plus loop exit and queue setup.
fn small_runtime() -> (ManuallyDrop<Runtime>, u32) {
    let shard_count = u32::from(kani::any::<u8>() % 4) + 1;
    (runtime_with_count(shard_count), shard_count)
}

fn runtime_with_count(shard_count: u32) -> ManuallyDrop<Runtime> {
    let Some(count) = usize::try_from(shard_count)
        .ok()
        .and_then(NonZeroUsize::new)
    else {
        panic!("one to four shards fit usize");
    };
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 1,
        step_budget_per_tick: 1,
        max_active_runs: 1,
        max_open_gates: 1,
        policy: vb_core::RuntimePolicy::Relaxed,
    };
    let Ok(runtime) = Runtime::new_for_tests_and_benchmarks_only(count, config) else {
        panic!("bounded shard configuration must be valid");
    };
    ManuallyDrop::new(runtime)
}

fn make_answer(run: RunId) -> AskAnswer {
    AskAnswer {
        ticket: AskTicket {
            run,
            ask_step: StepIdx::ZERO,
            resume_step: StepIdx::new(1),

            answer_slot: vb_core::ids::SlotIdx::ZERO,
            boundary_seq: vb_storage::EventSeq::ZERO,
        },
        answer_slot: SlotIdx::new(0),
        value: SlotValue::Bool(true),
        taint: Taint::Clean,
        encoded_len: 1u32,
    }
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::stub(Shard::preflight_owned_activation, reject_owned_activation)]
#[kani::unwind(8)]
fn kani_sxkz6_answer_ask_unknown_run_returns_not_found() {
    let (runtime, _) = small_runtime();
    let run = RunId::new(kani::any());
    let answer = make_answer(run);

    let result = ManuallyDrop::new(runtime.answer_ask(answer));
    kani::assert(
        matches!(&*result, Err(RuntimeError::RunNotFound)),
        "answer_ask on unknown run must return RunNotFound",
    );
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::unwind(8)]
fn kani_sxkz6_list_events_unknown_run_returns_not_found() {
    let (runtime, _) = small_runtime();
    let run = RunId::new(kani::any());

    let result = ManuallyDrop::new(runtime.list_events(run));
    kani::assert(
        matches!(&*result, Err(RuntimeError::RunNotFound)),
        "list_events on unknown run must return RunNotFound",
    );
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::unwind(8)]
fn kani_sxkz6_take_inspect_unknown_run_returns_not_found() {
    let (mut runtime, _) = small_runtime();
    let run = RunId::new(kani::any());

    let result = ManuallyDrop::new(runtime.take_inspect_response(run));
    kani::assert(
        matches!(&*result, Err(RuntimeError::RunNotFound)),
        "take_inspect_response on unknown run must return RunNotFound",
    );
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::unwind(8)]
fn kani_sxkz6_capture_timer_entry_unknown_run_returns_not_found() {
    let (runtime, _) = small_runtime();
    let run = RunId::new(kani::any());

    let result = ManuallyDrop::new(runtime.capture_timer_entry(run));
    kani::assert(
        matches!(&*result, Err(RuntimeError::RunNotFound)),
        "capture_timer_entry on unknown run must return RunNotFound",
    );
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::stub(Shard::preflight_owned_activation, reject_owned_activation)]
#[kani::unwind(8)]
fn kani_sxkz6_timer_entry_fired_unknown_run_returns_not_found() {
    let (runtime, _) = small_runtime();
    let run = RunId::new(kani::any());

    let entry = TimerEntry {
        run,
        generation: 0,
        deadline: Instant::now(),
        kind: PendingTimerKind::Ask,
    };
    let result = ManuallyDrop::new(runtime.timer_entry_fired(entry));
    kani::assert(
        matches!(&*result, Err(RuntimeError::RunNotFound)),
        "timer_entry_fired on unknown run must return RunNotFound",
    );
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::stub(Shard::preflight_owned_activation, reject_owned_activation)]
#[kani::unwind(8)]
fn kani_sxkz6_shard_index_bounded() {
    let (runtime, count) = small_runtime();
    let run = RunId::new(kani::any());
    let index = observed_home(&runtime, count, run);
    assert!(index < count);
    assert_eq!(u64::from(index), run.get() % u64::from(count));
}

// An empty runtime has neither an owner nor a pending route, so cancel_run
// falls back to the private Runtime::shard_index. Observe the production
// routing choice by inspecting which queue received the cancellation.
fn observed_home(runtime: &Runtime, count: u32, run: RunId) -> u32 {
    assert!(ManuallyDrop::new(runtime.cancel_run(run)).is_ok());
    let mut home = None;
    for index in 0..count {
        let Ok(status) = runtime.shard_status(index) else {
            panic!("shard index within construction count");
        };
        match status.command_queue_depth {
            0 => {}
            1 => assert!(home.replace(index).is_none()),
            _ => panic!("one cancellation cannot append multiple commands"),
        }
    }
    let Some(index) = home else {
        panic!("cancellation must reach one shard");
    };
    index
}

// Kani #5101: fixed keys leave map iteration order outside this proof.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
#[kani::stub(Shard::new_with_journal_and_quota, build_in_memory_shard)]
#[kani::stub(Shard::preflight_owned_activation, reject_owned_activation)]
#[kani::unwind(8)]
fn kani_sxkz6_shard_index_determinism() {
    let count = u32::from(kani::any::<u8>() % 4) + 1;
    let run = RunId::new(kani::any());
    let first = runtime_with_count(count);
    let second = runtime_with_count(count);
    assert_eq!(
        observed_home(&first, count, run),
        observed_home(&second, count, run)
    );
}
