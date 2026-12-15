#![forbid(unsafe_code)]

use vb_core::value::Taint;
use vb_core::value_store::{ObjectField, ValueStore};
use vb_core::{ConstValue, ExprOp, ExprProgram, ObjectId, SlotIdx, SlotValue, SymbolId};
use vb_expr::{ExprError, ExprResult, compile_expr, eval_expr_program_with_store};

fn resolve_slot(reference: &str) -> Option<SlotIdx> {
    match reference {
        "$a" => Some(SlotIdx::new(0)),
        "$b" => Some(SlotIdx::new(1)),
        "$c" => Some(SlotIdx::new(2)),
        _ => None,
    }
}

fn compile_slots(
    source: &str,
    operation: ExprOp,
    third_operand: bool,
) -> ExprResult<(ExprProgram, Vec<ConstValue>)> {
    let (program, constants) = compile_expr(source, &resolve_slot)?;
    assert_slot_program(&program, &constants, operation, third_operand);
    Ok((program, constants))
}

fn assert_slot_program(
    program: &ExprProgram,
    constants: &[ConstValue],
    operation: ExprOp,
    third_operand: bool,
) {
    let mut expected = vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
    ];
    if third_operand {
        expected.push(ExprOp::LoadSlot(SlotIdx::new(2)));
    }
    expected.push(operation);
    assert_eq!(program.ops.as_ref(), expected.as_slice());
    assert_eq!(constants, &[]);
}

fn assert_text_order(source: &str, operation: ExprOp, part: &str) -> ExprResult<()> {
    let (program, constants) = compile_slots(source, operation, false)?;
    let mut store = ValueStore::new();
    let whole = store.insert_symbol("north-middle-south")?;
    let part = store.insert_symbol(part)?;
    let absent = store.insert_symbol("absent")?;
    assert_text_cases(&program, &constants, &mut store, whole, part, absent);
    Ok(())
}

fn assert_text_cases(
    program: &ExprProgram,
    constants: &[ConstValue],
    store: &mut ValueStore,
    whole: SymbolId,
    part: SymbolId,
    absent: SymbolId,
) {
    let before = store.clone();
    for (left, right, expected) in [
        (whole, part, true),
        (part, whole, false),
        (whole, absent, false),
    ] {
        let slots = [
            Some(SlotValue::Symbol(left)),
            Some(SlotValue::Symbol(right)),
        ];
        assert_eq!(
            eval_expr_program_with_store(program, &slots, constants, store),
            Ok(SlotValue::Bool(expected)),
            "slots={slots:?}"
        );
        assert_eq!(*store, before);
    }
}

#[test]
fn compiled_contains_preserves_haystack_then_needle() -> ExprResult<()> {
    assert_text_order("contains($a, $b)", ExprOp::Contains, "middle")
}

#[test]
fn compiled_starts_with_preserves_text_then_prefix() -> ExprResult<()> {
    assert_text_order("starts_with($a, $b)", ExprOp::StartsWith, "north")
}

#[test]
fn compiled_ends_with_preserves_text_then_suffix() -> ExprResult<()> {
    assert_text_order("ends_with($a, $b)", ExprOp::EndsWith, "south")
}

const ORIGINAL_ITEMS: [SlotValue; 2] = [SlotValue::I64(7), SlotValue::Bool(false)];
const APPENDED_ITEMS: [SlotValue; 3] = [
    SlotValue::I64(7),
    SlotValue::Bool(false),
    SlotValue::I64(99),
];

fn assert_append_result(
    source: &str,
    condition: Option<bool>,
    expected: &[SlotValue],
) -> ExprResult<()> {
    let operation = if condition.is_some() {
        ExprOp::AppendIf
    } else {
        ExprOp::Append
    };
    let (program, constants) = compile_slots(source, operation, condition.is_some())?;
    let mut store = ValueStore::new();
    let original = store.insert_list(ORIGINAL_ITEMS.to_vec().into_boxed_slice())?;
    let slots = [
        Some(SlotValue::List(original)),
        Some(SlotValue::I64(99)),
        condition.map(SlotValue::Bool),
    ];
    let value = eval_expr_program_with_store(&program, &slots, &constants, &mut store)?;
    let SlotValue::List(result) = value else {
        return Err(ExprError::UnexpectedToken {
            token: "expected list result".into(),
        });
    };
    assert_list_contents(store.list(result)?, store.list(original)?, expected);
    Ok(())
}

fn assert_list_contents(result: &[SlotValue], original: &[SlotValue], expected: &[SlotValue]) {
    assert_eq!(result, expected);
    assert_eq!(original, ORIGINAL_ITEMS.as_slice());
}

#[test]
fn compiled_append_preserves_list_then_item() -> ExprResult<()> {
    assert_append_result("append($a, $b)", None, &APPENDED_ITEMS)
}

#[test]
fn compiled_append_if_true_appends_the_exact_item() -> ExprResult<()> {
    assert_append_result("append_if($a, $b, $c)", Some(true), &APPENDED_ITEMS)
}

#[test]
fn compiled_append_if_false_preserves_exact_contents() -> ExprResult<()> {
    assert_append_result("append_if($a, $b, $c)", Some(false), &ORIGINAL_ITEMS)
}

#[test]
fn compiled_has_preserves_object_then_key() -> ExprResult<()> {
    let (program, constants) = compile_slots("has($a, $b)", ExprOp::Has, false)?;
    let mut store = ValueStore::new();
    let present = store.insert_symbol("present")?;
    let absent = store.insert_symbol("absent")?;
    let object = store
        .insert_object(vec![ObjectField::clean(present, SlotValue::I64(41))].into_boxed_slice())?;
    assert_membership(&program, &constants, &mut store, object, present, absent);
    Ok(())
}

fn assert_membership(
    program: &ExprProgram,
    constants: &[ConstValue],
    store: &mut ValueStore,
    object: ObjectId,
    present: SymbolId,
    absent: SymbolId,
) {
    let before = store.clone();
    for (key, expected) in [(present, true), (absent, false)] {
        let slots = [
            Some(SlotValue::Object(object)),
            Some(SlotValue::Symbol(key)),
        ];
        assert_eq!(
            eval_expr_program_with_store(program, &slots, constants, store),
            Ok(SlotValue::Bool(expected)),
            "slots={slots:?}"
        );
        assert_eq!(*store, before);
    }
}

#[test]
fn compiled_merge_preserves_right_wins_values_taints_and_field_order() -> ExprResult<()> {
    let (program, constants) = compile_slots("merge($a, $b)", ExprOp::Merge, false)?;
    let mut store = ValueStore::new();
    let left_key = store.insert_symbol("left-only")?;
    let shared_key = store.insert_symbol("shared")?;
    let right_key = store.insert_symbol("right-only")?;
    let left_only = ObjectField::clean(left_key, SlotValue::I64(10));
    let left_shared = ObjectField::clean(shared_key, SlotValue::I64(20));
    let right_shared = ObjectField::with_taint(shared_key, SlotValue::I64(30), Taint::Secret);
    let right_only = ObjectField::clean(right_key, SlotValue::I64(40));
    let left_fields = [left_only, left_shared];
    let right_fields = [right_shared, right_only];
    let left = store.insert_object(left_fields.to_vec().into_boxed_slice())?;
    let right = store.insert_object(right_fields.to_vec().into_boxed_slice())?;
    let slots = [
        Some(SlotValue::Object(left)),
        Some(SlotValue::Object(right)),
    ];
    let value = eval_expr_program_with_store(&program, &slots, &constants, &mut store)?;
    let SlotValue::Object(merged) = value else {
        return Err(ExprError::UnexpectedToken {
            token: "expected object result".into(),
        });
    };
    assert_merge(
        store.object_field_with_taint(merged, shared_key)?,
        store.object(merged)?,
        store.object(left)?,
        store.object(right)?,
        left_fields,
        right_fields,
    );
    Ok(())
}

fn assert_merge(
    shared: (SlotValue, Taint),
    merged: &[ObjectField],
    left: &[ObjectField],
    right: &[ObjectField],
    expected_left: [ObjectField; 2],
    expected_right: [ObjectField; 2],
) {
    let [left_only, _] = expected_left;
    let [right_shared, right_only] = expected_right;
    assert_eq!(shared, (SlotValue::I64(30), Taint::Secret));
    assert_eq!(merged, &[left_only, right_shared, right_only]);
    assert_eq!(left, expected_left.as_slice());
    assert_eq!(right, expected_right.as_slice());
}

#[test]
fn compiled_arithmetic_keeps_noncommutative_operand_order() -> ExprResult<()> {
    fn assert_arithmetic(
        actual: SlotValue,
        expected: i64,
        before: &ValueStore,
        after: &ValueStore,
    ) {
        assert_eq!(actual, SlotValue::I64(expected));
        assert_eq!(after, before);
    }

    let mut store = ValueStore::new();
    let before = store.clone();
    let slots = [Some(SlotValue::I64(21)), Some(SlotValue::I64(3))];
    for (source, operation, expected) in [("$a - $b", ExprOp::Sub, 18), ("$a / $b", ExprOp::Div, 7)]
    {
        let (program, constants) = compile_slots(source, operation, false)?;
        let actual = eval_expr_program_with_store(&program, &slots, &constants, &mut store)?;
        assert_arithmetic(actual, expected, &before, &store);
    }
    Ok(())
}

#[test]
fn incomplete_helper_operands_underflow_without_store_changes() -> ExprResult<()> {
    let mut store = ValueStore::new();
    let list = store.insert_list(ORIGINAL_ITEMS.to_vec().into_boxed_slice())?;
    let slots = [
        Some(SlotValue::List(list)),
        Some(SlotValue::I64(99)),
        Some(SlotValue::Bool(true)),
    ];
    let before = store.clone();
    for (source, operation, third) in [
        ("append($a, $b)", ExprOp::Append, false),
        ("append_if($a, $b, $c)", ExprOp::AppendIf, true),
    ] {
        let (program, constants) = compile_slots(source, operation, third)?;
        let remaining = program.ops.get(1..).ok_or(ExprError::UnexpectedEof)?;
        let malformed = ExprProgram {
            ops: remaining.to_vec().into_boxed_slice(),
            max_stack: program.max_stack,
        };
        let outcome = eval_expr_program_with_store(&malformed, &slots, &constants, &mut store);
        assert_underflow(outcome, &before, &store);
    }
    Ok(())
}

fn assert_underflow(outcome: ExprResult<SlotValue>, before: &ValueStore, after: &ValueStore) {
    assert_eq!(outcome, Err(ExprError::StackUnderflow));
    assert_eq!(after, before);
}
