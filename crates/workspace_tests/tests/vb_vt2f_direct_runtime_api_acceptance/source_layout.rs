use velvet_ballistics_workspace_tests::try_assert_eq;

use super::source_wait::SOURCE;
use super::*;
use vb_compile::compile_workflow;

fn compile(source: &str) -> Result<CompiledWorkflow, String> {
    compile_workflow(source.as_bytes()).map_err(|e| format!("compile: {e:?}"))
}

#[test]
fn numeric_vs_named_refs() -> Result<(), String> {
    let compiled_named = compile(SOURCE)?;
    try_assert_eq!(compiled_named.node_count(), 5)?;

    let wait_source = SOURCE.replace("ask:", "wait:").replace("prompt:", "event:");
    let compiled_wait = compile(&wait_source)?;
    try_assert_eq!(compiled_wait.node_count(), 4)?;

    let named_variants = vec![
        SOURCE.replace("$alias", "$seed"),
        SOURCE.replace("$alias", "$step.seed"),
        SOURCE.replace("$alias", "$steps.seed"),
        SOURCE.replace("$steps.clock", "$duration"),
        SOURCE.replace("$steps.clock", "$clock"),
        SOURCE.replace("$steps.clock", "$step.clock"),
    ];

    for named_source in &named_variants {
        let compiled = compile(named_source)?;
        try_assert_eq!(compiled.node_count(), compiled_named.node_count())?;
        try_assert_eq!(compiled.to_parts().nodes, compiled_named.to_parts().nodes)?;
        try_assert_eq!(compiled.slot_count(), compiled_named.slot_count())?;

        let wait_named = named_source
            .replace("ask:", "wait:")
            .replace("prompt:", "event:");
        let compiled_wait_named = compile(&wait_named)?;
        try_assert_eq!(compiled_wait_named.node_count(), compiled_wait.node_count())?;
        try_assert_eq!(
            compiled_wait_named.to_parts().nodes,
            compiled_wait.to_parts().nodes
        )?;
        try_assert_eq!(compiled_wait_named.slot_count(), compiled_wait.slot_count())?;
    }

    let baseline = compiled_named
        .node(StepIdx::new(2))
        .ok_or("missing baseline node")?;
    match &baseline.kind {
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => {
            try_assert_eq!(*prompt, SlotIdx::new(0))?;
            try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(1)))?;
        }
        _ => return Err("baseline should be Ask node".into()),
    }

    let wait_node = compiled_wait
        .node(StepIdx::new(2))
        .ok_or("missing wait node")?;
    match &wait_node.kind {
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            try_assert_eq!(*event, SlotIdx::new(0))?;
            try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(1)))?;
        }
        _ => return Err("wait should be WaitEvent node".into()),
    }

    Ok(())
}

#[test]
fn absent_timeout_and_same_id_alias() -> Result<(), String> {
    let no_timeout = SOURCE.replace("      timeout: \"$steps.clock\"\n", "");
    let compiled = compile(&no_timeout)?;
    try_assert_eq!(compiled.node_count(), 5)?;
    let node = compiled.node(StepIdx::new(2)).ok_or("missing node")?;
    match &node.kind {
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => {
            try_assert_eq!(*prompt, SlotIdx::new(0))?;
            try_assert_eq!(*timeout_slot, Deadline::Unset)?;
        }
        _ => return Err("should be Ask node".into()),
    }

    let wait_no_timeout = no_timeout
        .replace("ask:", "wait:")
        .replace("prompt:", "event:");
    let Err(errors) = compile_workflow(wait_no_timeout.as_bytes()) else {
        return Err("a wait on an event alone must be refused".into());
    };
    let [
        vb_compile::CompileError::StepFieldShape {
            step,
            field,
            expected,
        },
    ] = errors.0.as_slice()
    else {
        return Err(format!("wrong refusal: {errors:?}"));
    };
    try_assert_eq!(*step, 2)?;
    try_assert_eq!(*field, "wait.timeout")?;
    try_assert_eq!(
        *expected,
        "set, because no event can be delivered yet and the wait would never end"
    )?;

    let same_id_alias = SOURCE
        .replace("output: alias", "output: seed")
        .replace("$alias", "$seed");
    let compiled_same = compile(&same_id_alias)?;
    let compiled_orig = compile(SOURCE)?;
    try_assert_eq!(compiled_same.node_count(), compiled_orig.node_count())?;
    try_assert_eq!(
        compiled_same.to_parts().nodes,
        compiled_orig.to_parts().nodes
    )?;

    Ok(())
}

#[test]
fn input_and_vars_slot_allocation() -> Result<(), String> {
    let input_source = SOURCE
        .replace("steps:", "inputs:\n  num: number\nsteps:")
        .replace("$alias", "$input.num")
        .replace("$steps.clock", "$input.num");
    let compiled_input = compile(&input_source)?;
    try_assert_eq!(compiled_input.node_count(), 5)?;
    let ask_node = compiled_input
        .node(StepIdx::new(2))
        .ok_or("missing ask node")?;
    match &ask_node.kind {
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => {
            try_assert_eq!(*prompt, SlotIdx::new(2))?;
            try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(2)))?;
        }
        _ => return Err("should be Ask node".into()),
    }

    let vars_source = SOURCE
        .replace("steps:", "vars:\n  num: 42\nsteps:")
        .replace("$alias", "$vars.num")
        .replace("$steps.clock", "$vars.num");
    let compiled_vars = compile(&vars_source)?;
    try_assert_eq!(compiled_vars.node_count(), 6)?;
    let ask_node_vars = compiled_vars
        .node(StepIdx::new(3))
        .ok_or("missing ask node")?;
    match &ask_node_vars.kind {
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => {
            try_assert_eq!(*prompt, SlotIdx::new(2))?;
            try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(2)))?;
        }
        _ => return Err("should be Ask node".into()),
    }

    let wait_input = input_source
        .replace("ask:", "wait:")
        .replace("prompt:", "event:");
    let compiled_wait_input = compile(&wait_input)?;
    try_assert_eq!(compiled_wait_input.node_count(), 4)?;
    let wait_node = compiled_wait_input
        .node(StepIdx::new(2))
        .ok_or("missing wait node")?;
    match &wait_node.kind {
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            try_assert_eq!(*event, SlotIdx::new(2))?;
            try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(2)))?;
        }
        _ => return Err("should be WaitEvent node".into()),
    }

    let wait_vars = vars_source
        .replace("ask:", "wait:")
        .replace("prompt:", "event:");
    let compiled_wait_vars = compile(&wait_vars)?;
    try_assert_eq!(compiled_wait_vars.node_count(), 5)?;
    let wait_node_vars = compiled_wait_vars
        .node(StepIdx::new(3))
        .ok_or("missing wait node")?;
    match &wait_node_vars.kind {
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            try_assert_eq!(*event, SlotIdx::new(2))?;
            try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(2)))?;
        }
        _ => return Err("should be WaitEvent node".into()),
    }

    Ok(())
}

#[test]
fn numeric_operands_are_literals_not_slot_references() -> Result<(), String> {
    let ask = SOURCE.replace("$alias", "0").replace("$steps.clock", "1");
    let wait = ask.replace("ask:", "wait:").replace("prompt:", "event:");
    for (source, count, kind) in [
        (
            ask,
            7,
            CompiledNodeKind::Ask {
                prompt: SlotIdx::new(2),
                timeout_slot: Deadline::Slot(SlotIdx::new(3)),
            },
        ),
        (
            wait,
            6,
            CompiledNodeKind::WaitEvent {
                event: SlotIdx::new(2),
                timeout_slot: Deadline::Slot(SlotIdx::new(3)),
            },
        ),
    ] {
        let compiled = compile(&source)?;
        try_assert_eq!(compiled.node_count(), count)?;
        for (step, slot, literal) in [(0, 2, 0), (1, 3, 1), (2, 0, 42), (3, 1, 1)] {
            let node = compiled
                .node(StepIdx::new(step))
                .ok_or("missing constant step")?;
            let CompiledNodeKind::SetConst { value } = node.kind else {
                return Err("expected constant".into());
            };
            try_assert_eq!(compiled.constant(value), Some(&ConstValue::I64(literal)))?;
            try_assert_eq!(node.output.slot(), Some(SlotIdx::new(slot)))?;
        }
        let suspend = compiled.node(StepIdx::new(4)).ok_or("missing suspension")?;
        try_assert_eq!(&suspend.kind, &kind)?;
    }
    Ok(())
}
