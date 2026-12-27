//! What `ListEvents` tells a client of a server nobody drains.
use super::IpcResponse;
use super::dispatch::dispatch_command;
use crate::{IpcCommand, IpcFrameHeader, IpcPayload, IpcTraceEvent, IpcTraceEventKind};
use std::num::NonZeroUsize;
use vb_core::workflow::node;
use vb_core::*;
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HISTORY: usize = 16;

fn workflow() -> Check<CompiledWorkflow> {
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "events".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::new([ConstValue::I64(1)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new(["value".into(), "done".into()]),
        input_slots: Box::default(),
    })?)
}

struct Daemon(Runtime);

impl Daemon {
    fn new() -> Check<Self> {
        let config = ShardConfig {
            policy: vb_core::policy::RuntimePolicy::Relaxed,
            trace_capacity: HISTORY,
            ..ShardConfig::default()
        };
        Ok(Self(Runtime::new_for_tests_and_benchmarks_only(
            NonZeroUsize::MIN,
            config,
        )?))
    }

    fn finish(&mut self, run: u64) -> Check {
        let run = RunId::new(run);
        self.0
            .admit_compiled_submission(run, workflow()?, &[], CapabilitySet::empty(), &[])?;
        self.0.tick_all()?;
        Ok(())
    }

    fn events(&mut self, run: u64, from_sequence: u64) -> Check<Vec<IpcTraceEvent>> {
        let run_id = RunId::new(run);
        let payload = postcard::to_allocvec(&IpcPayload::ListEvents {
            run_id,
            from_sequence,
        })?;
        let header = IpcFrameHeader::new(IpcCommand::ListEvents, 0, 1, 0);
        match dispatch_command(&header, &payload, &mut self.0) {
            IpcResponse::Events { events } => Ok(events),
            other => Err(format!("{other:?}").into()),
        }
    }
}

#[test]
fn a_new_run_has_events_after_the_ring_filled_up() -> Check {
    let mut daemon = Daemon::new()?;
    for run in 1..=20 {
        daemon.finish(run)?;
        let events = daemon.events(run, 0)?;
        let finished = IpcTraceEventKind::RunFinished {
            run: RunId::new(run),
        };
        assert_eq!(
            events.last().map(|event| &event.kind),
            Some(&finished),
            "run {run}"
        );
    }
    Ok(())
}

#[test]
fn an_event_keeps_its_number_while_older_ones_leave() -> Check {
    let mut daemon = Daemon::new()?;
    daemon.finish(1)?;
    daemon.finish(2)?;
    let before = daemon.events(2, 0)?;
    daemon.finish(3)?;
    daemon.finish(4)?;
    let after = daemon.events(2, 0)?;
    assert!(!after.is_empty(), "history holds {HISTORY} events");
    assert!(before.ends_with(&after), "{before:?} then {after:?}");
    let last = after.last().ok_or("last event")?.sequence;
    assert_eq!(daemon.events(2, last)?.len(), 1);
    assert_eq!(daemon.events(2, last + 1)?, []);
    Ok(())
}
