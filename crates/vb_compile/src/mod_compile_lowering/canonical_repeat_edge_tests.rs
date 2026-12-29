use crate::{CompileError, compile_workflow};
use std::collections::BTreeSet;
use vb_core::workflow::{BranchContinuation, NodeContinuation, NodeOutput};
use vb_core::{CompiledNode, CompiledNodeKind, CompiledWorkflow, SlotIdx, StepIdx};

const HEADER: &str = "version: velvet-ballistics/v1\nname: repeat_edge\nwhen: {manual: {}}\n";

fn compile(text: &str) -> Result<CompiledWorkflow, String> {
    compile_workflow(text.as_bytes()).map_err(|e| format!("compile: {e:?}"))
}

fn node(workflow: &CompiledWorkflow, id: StepIdx) -> Result<&CompiledNode, String> {
    workflow
        .node(id)
        .ok_or_else(|| format!("missing node {id:?}"))
}

fn repeat_source(body: &str, attempts: u16) -> String {
    format!(
        "{HEADER}steps:\n  - id: s\n    set: {{output: seed, value: '1'}}\n  - id: r\n    repeat:\n      max_attempts: {attempts}\n      steps:\n{body}  - id: done\n    finish: {{result: '$seed'}}\n"
    )
}

/// Checks every repeat of the workflow, wherever the compiler placed it: its check goes back
/// to its own body, both ends name one finish node, and no two repeats share a counter.
/// Returns the attempts of the repeats in the order of their start nodes.
fn check_repeats(workflow: &CompiledWorkflow) -> Result<Vec<u16>, String> {
    let nodes = workflow.to_parts().nodes;
    let mut counters = BTreeSet::new();
    let mut attempts = Vec::new();
    for start in &nodes {
        let CompiledNodeKind::RepeatStart {
            max_attempts,
            body,
            done,
        } = &start.kind
        else {
            continue;
        };
        let counter: SlotIdx = start.output.slot().ok_or("repeat without a counter")?;
        check_condition!(counters.insert(counter), "two repeats count in {counter:?}");
        attempts.push(max_attempts.get());
        let finish = node(workflow, *done)?;
        check_condition!(
            matches!(finish.kind, CompiledNodeKind::RepeatFinish { .. }),
            "{finish:?}"
        );
        let checks = nodes.iter().filter(|node| {
            node.kind
                == CompiledNodeKind::RepeatCheck {
                    attempt_slot: counter,
                    done: *done,
                }
        });
        let checks = checks.collect::<Vec<_>>();
        check_assert_eq!(checks.len(), 1, "one check counts in {counter:?}");
        for check in checks {
            check_assert_eq!(check.routing.next, NodeContinuation::Step(*body));
            check_assert_eq!(check.output, NodeOutput::Slot(counter));
        }
    }
    let writes = nodes.iter().filter(|node| {
        !matches!(
            node.kind,
            CompiledNodeKind::RepeatStart { .. } | CompiledNodeKind::RepeatCheck { .. }
        )
    });
    for other in writes {
        if let Some(slot) = other.output.slot() {
            check_condition!(!counters.contains(&slot), "{other:?} overwrites a counter");
        }
    }
    Ok(attempts)
}

#[test]
fn repeat_under_for_each_keeps_its_routes() -> Result<(), String> {
    let text = format!(
        "{HEADER}inputs:\n  items: {{is: list, of: any, max: 4}}\nsteps:\n  - id: s\n    set: {{output: seed, value: '1'}}\n  - id: outer\n    for_each:\n      input: '$input.items'\n      variable: entry\n      steps:\n        - id: inner\n          repeat:\n            max_attempts: 2\n            steps:\n              - id: tick\n                set: {{output: ticked, value: '$entry'}}\n  - id: done\n    finish: {{result: '$seed'}}\n"
    );
    check_assert_eq!(check_repeats(&compile(&text)?)?, [2]);
    Ok(())
}

#[test]
fn repeat_under_collect_keeps_its_routes() -> Result<(), String> {
    let text = format!(
        "{HEADER}inputs:\n  items: {{is: list, of: any, max: 4}}\nsteps:\n  - id: s\n    set: {{output: seed, value: '1'}}\n  - id: outer\n    collect:\n      source: '$input.items'\n      variable: entry\n      pages: 2\n      steps:\n        - id: inner\n          repeat:\n            max_attempts: 1\n            steps:\n              - id: tick\n                set: {{output: ticked, value: '$entry'}}\n  - id: done\n    finish: {{result: '$seed'}}\n"
    );
    check_assert_eq!(check_repeats(&compile(&text)?)?, [1]);
    Ok(())
}

#[test]
fn repeat_in_a_choose_branch_rejoins_after_the_choice() -> Result<(), String> {
    let text = format!(
        "{HEADER}steps:\n  - id: s\n    set: {{output: seed, value: '1'}}\n  - id: flag\n    set: {{output: go, value: 'true'}}\n  - id: outer\n    choose:\n      branches:\n        - when: '$flag'\n          steps:\n            - id: inner\n              repeat:\n                max_attempts: 2\n                steps:\n                  - id: tick\n                    set: {{output: ticked, value: '7'}}\n      otherwise: done\n  - id: done\n    finish: {{result: '$seed'}}\n"
    );
    let workflow = compile(&text)?;
    check_assert_eq!(check_repeats(&workflow)?, [2]);
    let nodes = workflow.to_parts().nodes;
    let choice = nodes.iter().find_map(|node| match &node.kind {
        CompiledNodeKind::Choose {
            branches,
            otherwise,
        } => Some((branches.first().map(|branch| branch.target), *otherwise)),
        _ => None,
    });
    let Some((Some(branch), BranchContinuation::Target(after))) = choice else {
        return Err(format!("unexpected choice {choice:?}"));
    };
    check_condition!(matches!(
        node(&workflow, branch)?.kind,
        CompiledNodeKind::RepeatStart { .. }
    ));
    let finish = nodes
        .iter()
        .find(|node| matches!(node.kind, CompiledNodeKind::RepeatFinish { .. }))
        .ok_or("no repeat finish")?;
    check_assert_eq!(finish.routing.next, NodeContinuation::Step(after));
    Ok(())
}

#[test]
fn three_nested_repeats_keep_their_routes_and_counters_apart() -> Result<(), String> {
    let body = "        - id: mid\n          repeat:\n            max_attempts: 2\n            steps:\n              - id: inner\n                repeat:\n                  max_attempts: 1\n                  steps:\n                    - id: leaf\n                      set: {output: picked, value: '7'}\n";
    check_assert_eq!(
        check_repeats(&compile(&repeat_source(body, 3))?)?,
        [3, 2, 1]
    );
    Ok(())
}

#[test]
fn the_largest_number_of_attempts_is_kept() -> Result<(), String> {
    let body = "        - id: a\n          set: {output: x, value: '1'}\n";
    check_assert_eq!(
        check_repeats(&compile(&repeat_source(body, 65535))?)?,
        [65535]
    );
    Ok(())
}

#[test]
fn repeat_body_width_overflow_is_rejected() -> Result<(), String> {
    use crate::{StepAst, StepPrimitive};
    let steps: Vec<StepAst> = (0..=usize::from(u16::MAX))
        .map(|i| StepAst {
            id: format!("s{i}"),
            name: None,
            condition: None,
            primitive: StepPrimitive::Set {
                output: format!("v{i}"),
                value: String::from("1"),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        })
        .collect();
    match super::RepeatLayout::new(StepIdx::new(0), &steps) {
        Err(CompileError::StepIndexOutOfRange { .. }) => Ok(()),
        Err(other) => Err(format!("wrong diagnostic: {other:?}")),
        Ok(_) => Err(String::from("expected overflow rejection")),
    }
}
