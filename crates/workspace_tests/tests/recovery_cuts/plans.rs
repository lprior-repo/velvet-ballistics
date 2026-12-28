//! The plans of `specs/tla/RecoveryCuts.tla`, compiled from their sources.

use super::{RUN, TestResult, open_wait};
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::{
    ActionId, CompiledNodeKind as K, CompiledWorkflow, RuntimePolicy, SlotIdx, SlotValue, StepIdx,
    Taint, ValueStore, WorkflowDigest,
};
use vb_storage::{OwnedRunInputsRecordV1, RunHeaderRecord, RunSubmission, WorkflowSourceRecord};

/// What a handler does in the model: one plain step.
const PLAIN_HANDLER: &str = "set: {output: fallback, value: '2'}";

/// One case of the model: `shape-kind[-handled]-pace`.
pub(super) struct Plan {
    pub(super) workflow: CompiledWorkflow,
    pub(super) contracts: Box<[ActionContract]>,
    pub(super) source: WorkflowDigest,
    /// The inputs of a run that reads a list come with its submission.
    pub(super) submission: Option<RunSubmission>,
    /// The steps that wait for the outside, and the slots of their results.
    pub(super) mids: Vec<(StepIdx, Option<SlotIdx>)>,
    pub(super) steps_per_tick: u64,
    /// Nobody answers the question before its timer is due.
    pub(super) late: bool,
    /// The value of a scalar input. No wait of `after` can take the one that it gets.
    pub(super) input: SlotValue,
}

fn indent(body: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    body.lines().map(|line| format!("{pad}{line}\n")).collect()
}

fn mid(shape: &str, kind: &str, handler: Option<(&str, &str)>) -> TestResult<String> {
    let act = "do: {action: '0', input: '$vars.one'}";
    let body = match kind {
        "Act" => act.to_owned(),
        "Now" => format!("try_again: {{max_attempts: 2}}\n{act}"),
        "Later3" => format!("try_again: {{max_attempts: 3, delay: '1ms'}}\n{act}"),
        "Later" => format!("try_again: {{max_attempts: 2, delay: '1ms'}}\n{act}"),
        // Half of the questions have no timer.
        "Ask" if matches!(shape, "loop" | "lanes") => "ask: {prompt: '$vars.prompt'}".to_owned(),
        "Ask" => "ask: {prompt: '$vars.prompt', timeout: '$vars.hour'}".to_owned(),
        "Late" => "ask: {prompt: '$vars.prompt', timeout: '$vars.soon'}".to_owned(),
        "Wait" => "wait: {event: '$vars.one', timeout: '$vars.one'}".to_owned(),
        // The event stands in for a timeout, which the stored plan then does not have.
        "Open" => "wait: {event: '$vars.one', timeout: '$vars.one'}".to_owned(),
        "Break" => "set: {output: broken, value: '1 / ($vars.one - 1)'}".to_owned(),
        other => return Err(format!("unknown kind {other}").into()),
    };
    let Some((handler, work)) = handler else {
        return Ok(format!("- id: mid\n{}", indent(&body, 2)));
    };
    Ok(format!(
        "- id: mid\n  on_error: {{handler: {handler}}}\n{}- id: {handler}\n{}",
        indent(&body, 2),
        indent(work, 2)
    ))
}

fn source(shape: &str, kind: &str, handled: bool, work: &str) -> TestResult<String> {
    let tail = "- id: tail\n  set: {output: tail, value: '3'}\n";
    let grouped = matches!(shape, "lanes" | "chain");
    let inner = (handled && !grouped).then_some(("handler", work));
    let body = mid(shape, kind, inner)? + tail;
    // The handler of the group stands behind the group.
    let group = |body: &str| {
        let route = if handled {
            "  on_error: {handler: after}\n"
        } else {
            ""
        };
        format!(
            "- id: group\n{route}  together:\n    branches:\n      - label: first\n        steps:\n{}      - label: second\n        steps:\n          - id: other\n            set: {{output: other, value: '4'}}\n- id: after\n{}",
            indent(body, 10),
            indent(if handled { work } else { PLAIN_HANDLER }, 2)
        )
    };
    let steps = match shape {
        "line" => body,
        "loop" => format!(
            "- id: outer\n  repeat:\n    max_attempts: 2\n    steps:\n{}",
            indent(&body, 6)
        ),
        "lanes" => group(&body),
        "after" => {
            let first = "- id: first\n  on_error: {handler: rescue}\n  wait: {event: '$input.payload', timeout: '$vars.one'}\n- id: rescue\n  set: {output: rescue, value: '2'}\n- id: extra\n  set: {output: extra, value: '4'}\n";
            first.to_owned() + &body
        }
        "pair" => {
            let more = mid(shape, kind, None)? + tail;
            body + &more.replace("mid", "next").replace("tail", "end")
        }
        "chain" => {
            let more = mid(shape, kind, None)? + tail;
            group(&body) + &more.replace("mid", "next").replace("tail", "end")
        }
        "pages" => format!(
            "- id: outer\n  collect:\n    variable: page_outer\n    source: $input.items\n    pages: 2\n    items: 1\n    steps:\n{}",
            indent(&body, 6)
        ),
        other => return Err(format!("unknown shape {other}").into()),
    };
    let inputs = match shape {
        "pages" => "inputs: {items: {is: list, of: number, max: 2, secret: true}}\n",
        "after" => "inputs: {payload: {is: any}}\n",
        "line" | "pair" => "inputs: {payload: {is: number, secret: true}}\n",
        _ => "",
    };
    let vars = match kind {
        "Ask" => "prompt: 'Review', hour: 3600000",
        "Late" => "prompt: 'Review', soon: 1",
        _ => "one: 1, two: 2",
    };
    let result = match kind {
        "Ask" => "hour",
        "Late" => "soon",
        _ => "one",
    };
    Ok(format!(
        "version: velvet-ballistics/v1\nname: recovery_cuts\nwhen: {{manual: {{}}}}\n{inputs}vars: {{{vars}}}\nsteps:\n{}  - id: done\n    finish: {{result: '$vars.{result}'}}\n",
        indent(&steps, 2)
    ))
}

fn contracts(workflow: &CompiledWorkflow) -> TestResult<Box<[ActionContract]>> {
    let acts = |node: &vb_core::CompiledNode| matches!(node.kind, K::Do { .. });
    if !workflow.to_parts().nodes.iter().any(acts) {
        return Ok(Box::from([]));
    }
    Ok(Box::from([ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("recovery-cut")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 128,
        max_output_bytes: 128,
        timeout_ms: 5_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    }]))
}

fn submission(
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
    digest: WorkflowDigest,
    source: &str,
) -> TestResult<Option<RunSubmission>> {
    let [input] = workflow.input_slots() else {
        return Ok(None);
    };
    if !source.contains("is: list") {
        return Ok(None);
    }
    let mut store = ValueStore::with_max_slots(workflow.resource_contract().max_slots);
    let items = store.insert_list_with_taint(
        Box::from([SlotValue::I64(10), SlotValue::I64(20)]),
        Box::from([Taint::Secret, Taint::Clean]),
    )?;
    let roots = Box::from([(input.slot, SlotValue::List(items), Taint::Secret)]);
    let bundle = OwnedRootBundle::new(roots, store.checkpoint_v1(), workflow)?;
    let artifact = vb_storage::admission::prepare_compiled_artifact(
        workflow,
        RuntimePolicy::Strict,
        contracts,
    )?;
    let record = OwnedRunInputsRecordV1::new(RUN, artifact.digest, digest, &bundle, workflow)?;
    let header = RunHeaderRecord {
        run: RUN,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: super::now_ms()?,
    };
    let source = WorkflowSourceRecord {
        digest,
        source: source.as_bytes().to_vec(),
    };
    Ok(Some(RunSubmission::owned(
        source, artifact, record, header,
    )?))
}

impl Plan {
    pub(super) fn new(case: &str) -> TestResult<Self> {
        Self::with_handler(case, PLAIN_HANDLER)
    }

    /// The case with other work in its handler.
    pub(super) fn with_handler(case: &str, work: &str) -> TestResult<Self> {
        let parts: Vec<&str> = case.split('-').collect();
        let (shape, kind, handled, pace) = match *parts {
            [shape, kind, "handled", pace] => (shape, kind, true, pace),
            [shape, kind, pace] => (shape, kind, false, pace),
            _ => return Err(format!("unknown case {case}").into()),
        };
        let text = source(shape, kind, handled, work)?;
        let mut workflow = vb_compile::compile_workflow(text.as_bytes())
            .map_err(|error| format!("{case}: {error:?}"))?;
        if kind == "Open" {
            workflow = open_wait::without_wait_timeout(&workflow)?;
        }
        let waits = |kind: &K| matches!(kind, K::Do { .. } | K::Ask { .. } | K::WaitEvent { .. });
        let nodes = workflow.to_parts().nodes;
        let mids = nodes.iter().filter(|node| waits(&node.kind)).map(|node| {
            let next = node
                .routing
                .next
                .step()
                .and_then(|next| workflow.node(next));
            let answer = match next.map(|next| &next.kind) {
                Some(K::AskResume { answer }) => Some(*answer),
                _ => node.output.slot(),
            };
            (node.id, answer)
        });
        // The first wait of `after` breaks at once: nobody ever sees it open.
        let mids = mids.skip(usize::from(shape == "after")).collect();
        let contracts = contracts(&workflow)?;
        let digest = WorkflowDigest::from_bytes(blake3::hash(text.as_bytes()).into());
        Ok(Self {
            submission: submission(&workflow, &contracts, digest, &text)?,
            mids,
            source: digest,
            contracts,
            workflow,
            late: kind == "Late",
            input: if shape == "after" {
                SlotValue::Bool(true)
            } else {
                SlotValue::I64(19)
            },
            steps_per_tick: if pace == "step" { 1 } else { 1_000 },
        })
    }
}
