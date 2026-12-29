use std::collections::BTreeSet;

use vb_core::engine::eval_expr_with_store;
use vb_core::errors::CoreError;
use vb_core::frame::RunFrame;
use vb_core::ids::{ExprIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue, Taint, join_taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ExprOp, ExprProgram, ResourceContract, WorkflowParts, node,
};

const OPERATIONS: &str = include_str!("fixtures/taint_operations.txt");
const TAINT_NAMES: [&str; 5] = [
    "Clean",
    "DerivedFromSecret",
    "Secret",
    "Random",
    "TimeDependent",
];
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Projection {
    kind: String,
    taint1: String,
    taint2: String,
    item_taint: String,
    control_taint: String,
    result: String,
    value: String,
    taint_out: String,
    effects: String,
    slots: String,
    slot_taints: String,
    written: u64,
    pc: u16,
    executed: u64,
    states: String,
    durability: String,
}

fn taint(name: &str) -> Result<Taint, String> {
    match name {
        "Clean" => Ok(Taint::Clean),
        "DerivedFromSecret" => Ok(Taint::DerivedFromSecret),
        "Secret" => Ok(Taint::Secret),
        "Random" => Ok(Taint::Random),
        "TimeDependent" => Ok(Taint::TimeDependent),
        _ => Err(format!("unknown taint {name}")),
    }
}

fn taint_name(taint: Taint) -> &'static str {
    match taint {
        Taint::Clean => "Clean",
        Taint::DerivedFromSecret => "DerivedFromSecret",
        Taint::Secret => "Secret",
        Taint::Random => "Random",
        Taint::TimeDependent => "TimeDependent",
        _ => "Unknown",
    }
}

fn frame(slot_count: u16) -> Result<RunFrame, String> {
    RunFrame::new(RunId::new(1), StepIdx::new(0), 1, slot_count).map_err(|error| error.to_string())
}

fn value_name(value: Option<SlotValue>) -> String {
    match value {
        None => "Empty".to_owned(),
        Some(SlotValue::I64(value)) => format!("I64:{value}"),
        Some(SlotValue::Bool(value)) => format!("Bool:{}", if value { "true" } else { "false" }),
        Some(SlotValue::List(id)) => format!("List:{}", id.get()),
        Some(_) => "Other".to_owned(),
    }
}

fn project(
    kind: &str,
    [taint1, taint2, item_taint, control_taint]: [Taint; 4],
    run: &RunFrame,
    result: &str,
    value: &str,
    taint_out: &str,
    effects: &str,
) -> Projection {
    let slots = run
        .slots_snapshot()
        .into_iter()
        .map(value_name)
        .collect::<Vec<_>>()
        .join(",");
    let slot_taints = run
        .taint_snapshot()
        .into_iter()
        .map(|value| taint_name(value).to_owned())
        .collect::<Vec<_>>()
        .join(",");
    let states = run
        .states_snapshot()
        .iter()
        .map(|state| match state {
            vb_core::frame::StepState::Pending => "Pending",
            vb_core::frame::StepState::Running => "Running",
            vb_core::frame::StepState::Succeeded => "Succeeded",
            vb_core::frame::StepState::Failed => "Failed",
            vb_core::frame::StepState::Skipped => "Skipped",
            vb_core::frame::StepState::Waiting => "Waiting",
            vb_core::frame::StepState::Asking => "Asking",
            vb_core::frame::StepState::Cancelled => "Cancelled",
            _ => "Unknown",
        })
        .collect::<Vec<_>>()
        .join(",");
    Projection {
        kind: kind.to_owned(),
        taint1: taint_name(taint1).to_owned(),
        taint2: taint_name(taint2).to_owned(),
        item_taint: taint_name(item_taint).to_owned(),
        control_taint: taint_name(control_taint).to_owned(),
        result: result.to_owned(),
        value: value.to_owned(),
        taint_out: taint_out.to_owned(),
        effects: effects.to_owned(),
        slots,
        slot_taints,
        written: run.written_slot_count(),
        pc: run.pc().get(),
        executed: run.executed(),
        states,
        durability: "NotApplicable".to_owned(),
    }
}

fn pair_plan(kind: &str) -> Result<CompiledWorkflow, String> {
    use vb_core::InputSlotKind::{Bool, I64, List};
    use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot};
    let input = |slot, kind| CompiledInputSlot {
        slot: SlotIdx::new(slot),
        kind,
        constraint: CompiledInputConstraint::required(),
    };
    let (input_slots, op): (Box<[_]>, _) = match kind {
        "ExprAdd" => (Box::new([input(0, I64), input(1, I64)]), ExprOp::Add),
        "ExprAnd" => (Box::new([input(0, Bool), input(1, Bool)]), ExprOp::And),
        "AppendIfTrue" | "AppendIfFalse" => (
            Box::new([input(0, List), input(1, I64), input(2, Bool)]),
            ExprOp::AppendIf,
        ),
        other => return Err(format!("unsupported expression operation {other}")),
    };
    let mut ops: Vec<_> = input_slots
        .iter()
        .map(|input| ExprOp::LoadSlot(input.slot))
        .collect();
    ops.push(op);
    let expression = ExprProgram::try_from_ops(ops.into()).map_err(|error| error.to_string())?;
    let slot_count = u16::try_from(input_slots.len()).map_err(|error| error.to_string())?;
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots,
        name: "taint_model".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::new([node(
            StepIdx::new(0),
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        )]),
        expressions: Box::new([expression]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(2), ConstValue::I64(3)]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|error| error.to_string())
}

fn item_value_name(value: SlotValue) -> String {
    match value {
        SlotValue::I64(value) => format!("I64:{value}"),
        SlotValue::Bool(value) => format!("Bool:{}", if value { "true" } else { "false" }),
        _ => "Other".to_owned(),
    }
}

fn run_pair(
    kind: &str,
    t1: Taint,
    t2: Taint,
    item_taint: Taint,
    control_taint: Taint,
) -> Result<Projection, String> {
    if kind == "Join" {
        return Ok(project(
            kind,
            [t1, t2, Taint::Clean, Taint::Clean],
            &frame(2)?,
            "Value",
            "NA",
            taint_name(join_taint(t1, t2)),
            "None",
        ));
    }
    let plan = pair_plan(kind)?;
    let mut run = frame(if matches!(kind, "AppendIfTrue" | "AppendIfFalse") {
        3
    } else {
        2
    })?;
    let mut store = ValueStore::new();
    let list_id = if matches!(kind, "AppendIfTrue" | "AppendIfFalse") {
        Some(
            store
                .insert_list_with_taint(Box::from([SlotValue::I64(1)]), Box::from([item_taint]))
                .map_err(|error| error.to_string())?,
        )
    } else {
        None
    };
    let first_value = match kind {
        "ExprAdd" => SlotValue::I64(2),
        "ExprAnd" => SlotValue::Bool(true),
        "AppendIfTrue" | "AppendIfFalse" => SlotValue::List(list_id.ok_or("list setup")?),
        _ => SlotValue::Null,
    };
    run.write_slot_with_taint(SlotIdx::new(0), first_value, t1)
        .map_err(|error| error.to_string())?;
    run.write_slot_with_taint(
        SlotIdx::new(1),
        match kind {
            "ExprAdd" => SlotValue::I64(3),
            "ExprAnd" => SlotValue::Bool(true),
            "AppendIfTrue" | "AppendIfFalse" => SlotValue::I64(7),
            _ => SlotValue::Null,
        },
        t2,
    )
    .map_err(|error| error.to_string())?;
    if matches!(kind, "AppendIfTrue" | "AppendIfFalse") {
        run.write_slot_with_taint(
            SlotIdx::new(2),
            SlotValue::Bool(kind == "AppendIfTrue"),
            control_taint,
        )
        .map_err(|error| error.to_string())?;
    }
    let lists_before = store.list_count();
    let (value, output_taint) = eval_expr_with_store(&plan, &run, &mut store, ExprIdx::new(0))
        .map_err(|error| error.to_string())?;
    let value = match value {
        SlotValue::I64(5) => "I64:5".to_owned(),
        SlotValue::Bool(true) => "Bool:true".to_owned(),
        SlotValue::List(new_id) => {
            let first = store
                .list_item_with_taint(new_id, 0)
                .map_err(|error| error.to_string())?;
            let old_id = list_id.ok_or("missing old list")?;
            let old_len = store.list(old_id).map_err(|e| e.to_string())?.len();
            let new_len = store.list(new_id).map_err(|e| e.to_string())?.len();
            let expected_len = if kind == "AppendIfTrue" { 2 } else { 1 };
            if old_len != 1 || new_len != expected_len {
                return Err(format!(
                    "{kind}: original length {old_len}, result length {new_len}"
                ));
            }
            let old = store
                .list_item_with_taint(old_id, 0)
                .map_err(|error| error.to_string())?;
            let second = if kind == "AppendIfTrue" {
                let item = store
                    .list_item_with_taint(new_id, 1)
                    .map_err(|error| error.to_string())?;
                format!(";{}@{}", item_value_name(item.0), taint_name(item.1))
            } else {
                String::new()
            };
            format!(
                "List:{}[{}@{}{}];old[{}@{}]",
                new_id.get(),
                item_value_name(first.0),
                taint_name(first.1),
                second,
                item_value_name(old.0),
                taint_name(old.1),
            )
        }
        _ => "Other".to_owned(),
    };
    Ok(project(
        kind,
        if matches!(kind, "AppendIfTrue" | "AppendIfFalse") {
            [t1, t2, item_taint, control_taint]
        } else {
            [t1, t2, Taint::Clean, Taint::Clean]
        },
        &run,
        "Ok",
        &value,
        taint_name(output_taint),
        match store.list_count().checked_sub(lists_before) {
            Some(0) => "None",
            Some(1) => "StoreList:1",
            _ => return Err(format!("{kind}: unexpected list allocation count")),
        },
    ))
}

fn run_frame_operation(kind: &str, t1: Taint, t2: Taint) -> Result<Projection, String> {
    let mut run = frame(2)?;
    if matches!(kind, "Overwrite" | "UpdateTaint") {
        run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), t1)
            .map_err(|error| error.to_string())?;
    }
    let outcome = match kind {
        "WriteEmpty" | "Overwrite" => run
            .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(7), t2)
            .map(|()| ("Ok", "WriteSlot:0:I64:7")),
        "UpdateTaint" | "WriteTaintEmpty" => run
            .write_taint(SlotIdx::new(0), t2)
            .map(|()| ("Ok", "WriteTaint:0")),
        "WriteOutOfBounds" => run
            .write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(7), t2)
            .map(|()| ("Ok", "WriteSlot:2:I64:7")),
        "WriteTaintOutOfBounds" => run
            .write_taint(SlotIdx::new(2), t2)
            .map(|()| ("Ok", "WriteTaint:2")),
        other => return Err(format!("unsupported frame operation {other}")),
    };
    let (result, effects) = match outcome {
        Ok((result, effect)) => (result.to_owned(), effect.to_owned()),
        Err(CoreError::SlotUninitialized { slot }) => (
            format!("SlotUninitialized:{}", slot.get()),
            "None".to_owned(),
        ),
        Err(CoreError::SlotOutOfBounds { slot }) => {
            (format!("SlotOutOfBounds:{}", slot.get()), "None".to_owned())
        }
        Err(error) => return Err(error.to_string()),
    };
    Ok(project(
        kind,
        [t1, t2, Taint::Clean, Taint::Clean],
        &run,
        &result,
        "NA",
        "NA",
        &effects,
    ))
}

fn rust_projections() -> Result<BTreeSet<Projection>, String> {
    let mut rows = BTreeSet::new();
    for t1_name in TAINT_NAMES {
        for t2_name in TAINT_NAMES {
            let t1 = taint(t1_name)?;
            let t2 = taint(t2_name)?;
            for kind in ["Join", "ExprAdd", "ExprAnd"] {
                rows.insert(run_pair(kind, t1, t2, Taint::Clean, Taint::Clean)?);
            }
            for kind in ["Overwrite", "UpdateTaint"] {
                rows.insert(run_frame_operation(kind, t1, t2)?);
            }
        }
    }
    for item_name in TAINT_NAMES {
        let item_taint = taint(item_name)?;
        for control_name in TAINT_NAMES {
            let control_taint = taint(control_name)?;
            for t1_name in TAINT_NAMES {
                let t1 = taint(t1_name)?;
                for t2_name in TAINT_NAMES {
                    let t2 = taint(t2_name)?;
                    for kind in ["AppendIfTrue", "AppendIfFalse"] {
                        rows.insert(run_pair(kind, t1, t2, item_taint, control_taint)?);
                    }
                }
            }
        }
    }
    for t2_name in TAINT_NAMES {
        let t2 = taint(t2_name)?;
        for kind in [
            "WriteEmpty",
            "WriteTaintEmpty",
            "WriteOutOfBounds",
            "WriteTaintOutOfBounds",
        ] {
            rows.insert(run_frame_operation(kind, Taint::Clean, t2)?);
        }
    }
    Ok(rows)
}

fn fixture_projections() -> Result<BTreeSet<Projection>, String> {
    let mut rows = BTreeSet::new();
    for (line_number, line) in OPERATIONS.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fields = line.split('|').collect::<Vec<_>>();
        let line_number = line_number
            .checked_add(1)
            .ok_or("fixture line number overflow")?;
        let [
            kind,
            taint1,
            taint2,
            item_taint,
            control_taint,
            result,
            value,
            taint_out,
            effects,
            slots,
            slot_taints,
            written,
            pc,
            executed,
            states,
            durability,
        ]: [&str; 16] = fields
            .as_slice()
            .try_into()
            .map_err(|_| format!("fixture line {line_number} has {} fields", fields.len()))?;
        let parse_num = |field: &str, label: &str| {
            field
                .parse::<u64>()
                .map_err(|error| format!("fixture line {}: invalid {label}: {error}", line_number))
        };
        let row = Projection {
            kind: kind.to_owned(),
            taint1: taint1.to_owned(),
            taint2: taint2.to_owned(),
            item_taint: item_taint.to_owned(),
            control_taint: control_taint.to_owned(),
            result: result.to_owned(),
            value: value.to_owned(),
            taint_out: taint_out.to_owned(),
            effects: effects.to_owned(),
            slots: slots.to_owned(),
            slot_taints: slot_taints.to_owned(),
            written: parse_num(written, "written count")?,
            pc: u16::try_from(parse_num(pc, "pc")?)
                .map_err(|error| format!("fixture line {}: invalid pc: {error}", line_number))?,
            executed: parse_num(executed, "executed count")?,
            states: states.to_owned(),
            durability: durability.to_owned(),
        };
        if !rows.insert(row) {
            return Err(format!("duplicate fixture row at line {}", line_number));
        }
    }
    Ok(rows)
}

#[test]
fn taint_model_replays_tlc_operations() -> Result<(), String> {
    let expected = fixture_projections()?;
    let actual = rust_projections()?;
    if expected != actual {
        let missing = actual.difference(&expected).collect::<Vec<_>>();
        let unexpected = expected.difference(&actual).collect::<Vec<_>>();
        return Err(format!(
            "taint model fixture mismatch; missing={missing:?}; unexpected={unexpected:?}"
        ));
    }
    let expected_rows = 25 * 5 + 5 * 4 + 625 * 2;
    if actual.len() != expected_rows {
        return Err(format!(
            "unexpected replay projection count {}",
            actual.len()
        ));
    }
    Ok(())
}
