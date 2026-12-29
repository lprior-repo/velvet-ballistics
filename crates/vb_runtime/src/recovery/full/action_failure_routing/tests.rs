use super::*;
use vb_core::RunId;
use vb_core::workflow::{ErrorRouting, ResourceContract, WorkflowParts, node};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(3);

/// An action whose handler is a wrapper around `body`.
fn plan(body: u16) -> Check<CompiledWorkflow> {
    let (step, slot) = (StepIdx::new, SlotIdx::new);
    let act = CompiledNodeKind::Do {
        action: ActionId::new(0),
        input: slot(0),
    };
    let wrapper = CompiledNodeKind::ErrorHandler {
        body: step(body),
        handler: step(2),
        error_slot: None.into(),
    };
    let finish = CompiledNodeKind::Finish { result: slot(0) };
    let mut failing = node(step(0), act, Some(slot(1)), Some(step(3)));
    failing.routing.error = ErrorRouting::Handler {
        handler: step(1),
        error_slot: None,
    };
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: "wrapped".into(),
        digest: vb_core::WorkflowDigest::from_bytes([9; 32]),
        nodes: Box::from([
            failing,
            node(step(1), wrapper, None, Some(step(3))),
            node(step(2), CompiledNodeKind::Nop, None, Some(step(3))),
            node(step(3), finish, None, None),
        ]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::default(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::default(),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: slot(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })?)
}

fn started(seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RUN,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn done(seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepSucceeded {
        run: RUN,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        output: SlotIdx::ZERO,
    }
}

fn goes_on_with(body: u16, tail: &[JournalEvent]) -> Check<Option<u16>> {
    let plan = plan(body)?;
    let route = handler_route_for_failure(&plan, StepIdx::ZERO).ok_or("no route")?;
    let pc = started_handler_pc(&plan, route, EventSeq::new(5), tail, Some(1), true);
    Ok(pc.map(StepIdx::get))
}

/// A stored plan may have a wrapper that is its own body. When a row says that it is
/// done, it is not run again.
#[test]
fn a_wrapper_that_is_its_own_body_is_not_run_twice() -> Check {
    check_assert_eq!(goes_on_with(1, &[started(6, 1)])?, Some(1));
    check_assert_eq!(goes_on_with(1, &[started(6, 1), done(7, 1)])?, None);
    check_assert_eq!(goes_on_with(2, &[started(6, 1), done(7, 1)])?, Some(2));
    check_assert_eq!(
        goes_on_with(2, &[started(6, 1), done(7, 1), started(8, 2)])?,
        Some(2)
    );
    Ok(())
}
