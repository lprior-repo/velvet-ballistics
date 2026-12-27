//! Kills a run after every one-step tick, recovers it from its journal, and requires the
//! recovered run to write the same history as a run that was never stopped.
#![forbid(unsafe_code)]

#[path = "handled_failure_crash_matrix/harness.rs"]
mod harness;
#[path = "handled_failure_crash_matrix/routing.rs"]
mod routing;
#[path = "handled_failure_crash_matrix/sources.rs"]
mod sources;

use harness::{TestResult, sweep_all};
use sources::{After, Case, Composite, Fault, Handler};

const LOOPS: [Composite; 4] = [
    Composite::ForEach,
    Composite::Parallel,
    Composite::Reduce,
    Composite::Collect,
];
const OTHERS: [Composite; 4] = [
    Composite::Root,
    Composite::Choose,
    Composite::Repeat,
    Composite::Together,
];

fn cases(composites: &[Composite], faults: &[Fault], handlers: &[Handler]) -> Vec<Case> {
    composites
        .iter()
        .flat_map(|&composite| {
            faults.iter().flat_map(move |&fault| {
                handlers.iter().map(move |&handler| Case {
                    composite,
                    fault,
                    handler,
                    after: After::Nothing,
                })
            })
        })
        .collect()
}

#[test]
fn a_failed_expression_or_guard_in_a_loop_recovers_at_every_tick() -> TestResult {
    sweep_all(&cases(
        &LOOPS,
        &[Fault::Expression, Fault::Guard, Fault::When],
        &[Handler::Plain, Handler::Chained],
    ))
}

#[test]
fn a_failed_expression_or_guard_outside_a_list_loop_recovers_at_every_tick() -> TestResult {
    sweep_all(&cases(
        &OTHERS,
        &[Fault::Expression, Fault::Guard, Fault::When],
        &[Handler::Plain, Handler::Chained],
    ))
}

#[test]
fn a_failed_composite_start_recovers_at_every_tick() -> TestResult {
    sweep_all(&cases(
        &[Composite::Root, Composite::ForEach, Composite::Repeat],
        &[Fault::ForEachStart, Fault::ReduceStart, Fault::CollectLimit],
        &[Handler::Plain, Handler::Chained],
    ))
}

#[test]
fn a_failed_suspension_recovers_at_every_tick() -> TestResult {
    sweep_all(&cases(
        &[Composite::Root, Composite::ForEach, Composite::Repeat],
        &[Fault::Ask, Fault::Wait],
        &[Handler::Plain, Handler::Chained],
    ))
}

#[test]
fn a_run_that_suspends_after_a_handled_failure_recovers() -> TestResult {
    let faults = [
        Fault::Expression,
        Fault::Guard,
        Fault::When,
        Fault::CollectLimit,
        Fault::ForEachStart,
        Fault::Ask,
    ];
    let after = [
        After::Ask,
        After::TimedWait,
        After::Action,
        After::DelayedRetry,
    ];
    let cases: Vec<_> = [Composite::Root, Composite::ForEach]
        .into_iter()
        .flat_map(|composite| {
            faults.into_iter().flat_map(move |fault| {
                after.into_iter().map(move |after| Case {
                    composite,
                    fault,
                    handler: Handler::Plain,
                    after,
                })
            })
        })
        .collect();
    sweep_all(&cases)
}

#[test]
fn a_failure_that_leaves_a_nested_composite_recovers_at_every_tick() -> TestResult {
    sweep_all(&cases(
        &[Composite::Root, Composite::ForEach, Composite::Repeat],
        &[Fault::LoopLeaf, Fault::BranchLeaf],
        &[Handler::Plain, Handler::Chained],
    ))?;
    // The compiler refuses a together block with a handler inside a concurrent lane.
    sweep_all(&cases(
        &[Composite::Parallel],
        &[Fault::LoopLeaf],
        &[Handler::Plain, Handler::Chained],
    ))
}
