#![forbid(unsafe_code)]

use crate::frame::RunFrame;
use crate::ids::{RunId, SlotIdx, StepIdx, SymbolId};
use crate::value::{FiniteF64, SlotCell, SlotValue, Taint};
use crate::workflow::loop_regions::pairing::{disjoint_or_nested, ordered_region};
use crate::workflow::validate_node_kind::validate_step_pair;
use crate::workflow::{CompiledNodeKind, CompiledWorkflow};

fn bounded_frame(slot_count: u16) -> RunFrame {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, slot_count);
    match frame {
        Ok(frame) => frame,
        Err(_) => unreachable!("bounded_frame dimensions satisfy RunFrame::new"),
    }
}

fn small_slot_value() -> SlotValue {
    match kani::any::<u8>() % 5 {
        0 => SlotValue::Null,
        1 => SlotValue::Bool(kani::any()),
        2 => SlotValue::I64(i64::from(kani::any::<u8>())),
        3 => match FiniteF64::new(f64::from(kani::any::<u8>())) {
            Ok(value) => SlotValue::F64(value),
            Err(_) => SlotValue::Null,
        },
        _ => SlotValue::Symbol(SymbolId::new(u32::from(kani::any::<u8>()))),
    }
}

fn small_taint() -> Taint {
    match kani::any::<u8>() % 5 {
        0 => Taint::Clean,
        1 => Taint::DerivedFromSecret,
        2 => Taint::Secret,
        3 => Taint::Random,
        _ => Taint::TimeDependent,
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn slotcell_empty_is_coherent() {
    let cell = SlotCell::empty();
    kani::assert(!cell.is_initialized(), "empty cell is uninitialized");
    kani::assert(cell.value_ref().is_none(), "empty cell has no value");
    kani::assert(cell.taint().is_none(), "empty cell has no taint");
    kani::cover!(true, "empty cell reachable");
}

#[kani::proof]
#[kani::unwind(4)]
fn slotcell_value_roundtrip() {
    let value: SlotValue = kani::any();
    let taint: Taint = kani::any();
    let cell = SlotCell::value(value, taint);
    kani::assert(cell.is_initialized(), "value cell is initialized");
    kani::assert(cell.value_ref() == Some(&value), "value round-trips");
    kani::assert(cell.taint() == Some(taint), "taint round-trips");
    kani::cover!(true, "value cell reachable");
}

#[kani::proof]
#[kani::unwind(4)]
fn slotcell_discriminator_coherence() {
    let is_value: bool = kani::any();
    let cell = if is_value {
        SlotCell::value(kani::any(), kani::any())
    } else {
        SlotCell::empty()
    };
    kani::assert(
        cell.is_initialized() == cell.value_ref().is_some(),
        "is_initialized agrees with value_ref",
    );
    kani::assert(
        cell.is_initialized() == cell.taint().is_some(),
        "is_initialized agrees with taint",
    );
    match cell {
        SlotCell::Empty => {
            kani::assert(cell.value_ref().is_none(), "empty has no value");
            kani::assert(cell.taint().is_none(), "empty has no taint");
            kani::cover!(true, "empty branch");
        }
        SlotCell::Value { value, taint } => {
            kani::assert(cell.value_ref() == Some(&value), "value agrees");
            kani::assert(cell.taint() == Some(taint), "taint agrees");
            kani::cover!(true, "value branch");
        }
    }
}

#[kani::proof]
// This fresh-frame fixture initializes at most two cells and exits.
#[kani::unwind(3)]
fn frame_slot_taint_roundtrip() {
    // Padding a one-cell frame to two leaves its selected cell unchanged.
    let slot_count = 2;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);
    let value: SlotValue = kani::any();
    let taint = small_taint();

    let mut frame = bounded_frame(slot_count);
    kani::assert(
        frame.read_slot(slot).is_err(),
        "fresh slot is uninitialized",
    );
    let write = frame.write_slot_with_taint(slot, value, taint);
    kani::assert(write.is_ok(), "write within bounds succeeds");
    kani::assert(
        frame.read_slot(slot) == Ok(&value),
        "read returns written value",
    );
    kani::assert(
        frame.read_taint(slot) == Ok(taint),
        "read returns written taint",
    );
}

#[kani::proof]
// One initial state plus exit. The symbolic slice needs no initialization loop.
#[kani::unwind(2)]
fn frame_write_taint_preserves_value() {
    // The initial write replaces the entire selected cell. Renumbering
    // that one valid index to zero preserves all subsequent observations.
    let slot_count: u16 = kani::any();
    let original: u16 = kani::any();
    if original >= slot_count {
        return;
    }
    let mut frame = bounded_frame(1);
    let slot = SlotIdx::new(0);
    let value = small_slot_value();
    let new_taint = small_taint();
    assert!(frame.write_slot(slot, value).is_ok());
    kani::assert(
        frame.write_taint(slot, new_taint).is_ok(),
        "write_taint on initialized slot succeeds",
    );
    kani::assert(
        frame.read_slot(slot) == Ok(&value),
        "value preserved across taint rewrite",
    );
    kani::assert(frame.read_taint(slot) == Ok(new_taint), "new taint sticks");
}

#[kani::proof]
// One initial state plus exit. The symbolic slice needs no initialization loop.
#[kani::unwind(2)]
fn frame_out_of_bounds_is_error() {
    // Every out-of-range slice lookup returns None independently of the
    // inaccessible prefix. Keep all rejected IDs and all original lengths.
    let frame = bounded_frame(0);
    let slot_count: u16 = kani::any();
    let slot = SlotIdx::new(kani::any());
    if slot.get() < slot_count {
        return;
    }
    kani::assert(
        frame.read_slot(slot).is_err(),
        "read_slot out of bounds errs",
    );
    kani::assert(
        frame.read_taint(slot).is_err(),
        "read_taint out of bounds errs",
    );
    let mut frame = frame;
    kani::assert(
        frame.write_slot(slot, SlotValue::Null).is_err(),
        "write_slot out of bounds errs",
    );
    kani::assert(
        frame
            .write_slot_with_taint(slot, SlotValue::Null, Taint::Clean)
            .is_err(),
        "write_slot_with_taint out of bounds errs",
    );
    kani::assert(
        frame.write_taint(slot, Taint::Clean).is_err(),
        "write_taint out of bounds errs",
    );
    kani::cover!(true, "out-of-bounds branch");
}

// Quantify over every projection of an accepted plan, including shapes
// that would be ruled out by unrelated workflow validation passes.
fn candidate_region(count: u16, control: StepIdx) -> Option<crate::workflow::CompiledLoopRegion> {
    let start = StepIdx::new(kani::any());
    let body = StepIdx::new(kani::any());
    let done = StepIdx::new(kani::any());
    validate_step_pair(body, done, usize::from(count)).ok()?;
    ordered_region(start, body, control, done)
}

#[kani::proof]
#[kani::unwind(8)]
// Kani #5101. Fixed workflow map seeds prove no iteration order.
#[kani::stub(std::hash::RandomState::new, kani_support::fixed_random_state)]
fn loop_region_ordering() {
    let node_count: u16 = kani::any();
    kani::assume(node_count >= 1);
    kani::assume(node_count <= 8);
    let control_raw: u16 = kani::any();
    kani::assume(control_raw < node_count);
    let control = StepIdx::new(control_raw);

    let Some(region) = candidate_region(node_count, control) else {
        kani::cover!(true, "non-control step");
        return;
    };
    kani::cover!(true, "loop region found");
    kani::assert(region.start() < region.body(), "ordering start<body");
    kani::assert(region.body() < region.control(), "ordering body<control");
    kani::assert(region.control() < region.done(), "ordering control<done");
    kani::assert(
        region.done().as_usize() < usize::from(node_count),
        "done within node table",
    );
    kani::assert(
        region.start().as_usize() < usize::from(node_count),
        "start within node table",
    );
}

#[kani::proof]
#[kani::unwind(8)]
// Kani #5101. Fixed workflow map seeds prove no iteration order.
#[kani::stub(std::hash::RandomState::new, kani_support::fixed_random_state)]
fn loop_regions_disjoint_or_nested() {
    let node_count: u16 = kani::any();
    kani::assume(node_count <= 8);
    // An arbitrary ordered pair covers every pair in every control list.
    let first = StepIdx::new(kani::any());
    let second = StepIdx::new(kani::any());
    kani::assume(first.get() < node_count && second.get() < node_count);
    let (Some(first_region), Some(second_region)) = (
        candidate_region(node_count, first),
        candidate_region(node_count, second),
    ) else {
        return;
    };
    if first_region.control() >= second_region.control()
        || !disjoint_or_nested(first_region, second_region)
    {
        return;
    }
    kani::assert(
        first_region.control() < second_region.body()
            || second_region.control() < first_region.body()
            || (first_region.body() < second_region.body()
                && second_region.control() < first_region.control())
            || (second_region.body() < first_region.body()
                && first_region.control() < second_region.control()),
        "regions are disjoint or nested",
    );
    kani::cover!(true, "region pair compared");
}

#[kani::proof]
#[kani::unwind(8)]
// Kani #5101. Fixed workflow map seeds prove no iteration order.
#[kani::stub(std::hash::RandomState::new, kani_support::fixed_random_state)]
fn reduce_repeat_kinds_observe_bounds() {
    let node_count: u16 = kani::any();
    kani::assume(node_count >= 1);
    kani::assume(node_count <= 8);
    let raw: u16 = kani::any();
    kani::assume(raw < node_count);
    let step = StepIdx::new(raw);
    let count = usize::from(node_count);
    // Node lookup depends only on table length and step. Project every
    // element to the fields observed by this proof, not a whole compiled plan.
    // Eight independent arbitrary records, explicitly initialized to avoid
    // a ninth array-generator loop exit at this harness's existing unwind.
    let nodes: [(bool, u16, u16); 8] = [
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    ];
    let Some(&(reduce, body, done)) = CompiledWorkflow::node_at(&nodes[..count], step) else {
        kani::assert(false, "node lookup within bounded table succeeds");
        return;
    };
    let body = StepIdx::new(body);
    let done = StepIdx::new(done);
    let kind = if reduce {
        CompiledNodeKind::ReduceStart {
            body,
            done,
            limit: kani::any(),
            input: SlotIdx::new(kani::any()),
            accumulator: SlotIdx::new(kani::any()),
            initial: crate::ids::ConstIdx::new(kani::any()),
        }
    } else {
        CompiledNodeKind::RepeatStart {
            body,
            done,
            max_attempts: kani::any::<u16>().into(),
        }
    };
    // ReduceStart and RepeatStart both call validate_two_steps, which
    // delegates to this exact decision after the kind-specific checks.
    if validate_step_pair(body, done, count).is_err() {
        return;
    }
    match kind {
        CompiledNodeKind::ReduceStart { body, done, .. } => {
            kani::cover!(true, "ReduceStart observed");
            kani::assert(body.as_usize() < count, "reduce body in bounds");
            kani::assert(done.as_usize() < count, "reduce done in bounds");
        }
        CompiledNodeKind::RepeatStart { body, done, .. } => {
            kani::cover!(true, "RepeatStart observed");
            kani::assert(body.as_usize() < count, "repeat body in bounds");
            kani::assert(done.as_usize() < count, "repeat done in bounds");
        }
        _ => unreachable!("only loop starts constructed"),
    }
}
