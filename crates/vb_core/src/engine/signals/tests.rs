use super::{EngineSignal, StepBudget};
use crate::limits::MAX_STEP_BUDGET;
use crate::value::{SlotValue, Taint};

mod spend;

fn ensure_equal<T>(actual: T, expected: T) -> Result<(), String>
where
    T: core::fmt::Debug + PartialEq,
{
    if actual == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, found {actual:?}"))
    }
}

#[test]
fn budget_new_clamps_to_max_step_budget() -> Result<(), String> {
    let over = StepBudget::new(MAX_STEP_BUDGET + 100);
    ensure_equal(over.remaining(), MAX_STEP_BUDGET)
}

#[test]
fn budget_new_zero_is_valid() -> Result<(), String> {
    let zero = StepBudget::new(0);
    ensure_equal(zero.remaining(), 0)
}

#[test]
fn budget_max_equals_max_step_budget_constant() -> Result<(), String> {
    ensure_equal(StepBudget::MAX.remaining(), MAX_STEP_BUDGET)
}

#[test]
fn budget_try_take_decrements_remaining() -> Result<(), String> {
    let mut b = StepBudget::new(3);
    ensure_equal(b.remaining(), 3)?;
    b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(b.remaining(), 2)?;
    b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(b.remaining(), 1)?;
    b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(b.remaining(), 0)?;
    let taken = b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(taken, false)?;
    ensure_equal(b.remaining(), 0)
}

#[test]
fn budget_try_take_returns_true_while_available() -> Result<(), String> {
    let mut b = StepBudget::new(1);
    ensure_equal(b.try_take().map_err(|e| e.to_string())?, true)?;
    ensure_equal(b.try_take().map_err(|e| e.to_string())?, false)
}

#[test]
fn budget_new_accepts_exact_max() -> Result<(), String> {
    let b = StepBudget::new(MAX_STEP_BUDGET);
    ensure_equal(b.remaining(), MAX_STEP_BUDGET)
}

#[test]
fn engine_signal_continue_is_not_terminal() -> Result<(), String> {
    let signal = EngineSignal::Continue;
    ensure_equal(matches!(signal, EngineSignal::Continue), true)
}

#[test]
fn engine_signal_finished_carries_value_and_taint() -> Result<(), String> {
    let signal = EngineSignal::Finished(SlotValue::I64(42), Taint::Clean);
    if let EngineSignal::Finished(value, taint) = signal {
        ensure_equal(value, SlotValue::I64(42))?;
        ensure_equal(taint, Taint::Clean)
    } else {
        Err("expected Finished variant".into())
    }
}

#[test]
fn engine_signal_finished_with_secret_taint() -> Result<(), String> {
    let signal = EngineSignal::Finished(SlotValue::Bool(true), Taint::Secret);
    if let EngineSignal::Finished(_, taint) = signal {
        ensure_equal(taint, Taint::Secret)
    } else {
        Err("expected Finished variant".into())
    }
}

#[test]
fn engine_signal_variants_are_distinct() -> Result<(), String> {
    let signals: Vec<EngineSignal> = vec![
        EngineSignal::Continue,
        EngineSignal::Finished(SlotValue::Null, Taint::Clean),
        EngineSignal::StepBudgetExhausted,
        EngineSignal::AwaitingAction,
        EngineSignal::AwaitingWait,
        EngineSignal::AwaitingAsk,
    ];
    for (i, sig) in signals.iter().enumerate() {
        for (j, other) in signals.iter().enumerate() {
            if i == j {
                ensure_equal(sig == other, true)?;
            } else {
                ensure_equal(sig == other, false)?;
            }
        }
    }
    Ok(())
}

#[test]
fn engine_signal_debug_format_contains_variant_name() -> Result<(), String> {
    let debug_str = format!("{:?}", EngineSignal::AwaitingAction);
    ensure_equal(debug_str.contains("AwaitingAction"), true)?;
    let debug_str = format!("{:?}", EngineSignal::StepBudgetExhausted);
    ensure_equal(debug_str.contains("StepBudgetExhausted"), true)
}

#[test]
fn budget_new_one_consumes_single_transition() -> Result<(), String> {
    let mut b = StepBudget::new(1);
    ensure_equal(b.remaining(), 1)?;
    let taken = b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(taken, true)?;
    ensure_equal(b.remaining(), 0)?;
    let taken_again = b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(taken_again, false)?;
    ensure_equal(b.remaining(), 0)
}

#[test]
fn budget_zero_never_returns_true() -> Result<(), String> {
    let mut b = StepBudget::new(0);
    ensure_equal(b.remaining(), 0)?;
    let taken = b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(taken, false)?;
    let taken2 = b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(taken2, false)?;
    ensure_equal(b.remaining(), 0)
}

#[test]
fn budget_max_decrements_by_one() -> Result<(), String> {
    let mut b = StepBudget::MAX;
    let initial = b.remaining();
    ensure_equal(initial, MAX_STEP_BUDGET)?;
    b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(b.remaining(), MAX_STEP_BUDGET.saturating_sub(1))
}

#[test]
fn budget_clamps_u64_max_to_max_step_budget() -> Result<(), String> {
    let b = StepBudget::new(u64::MAX);
    ensure_equal(b.remaining(), MAX_STEP_BUDGET)
}

#[test]
fn budget_remaining_never_increases() -> Result<(), String> {
    let mut b = StepBudget::new(5);
    let mut prev = b.remaining();
    for _ in 0..5 {
        b.try_take().map_err(|e| e.to_string())?;
        let cur = b.remaining();
        if cur > prev {
            return Err(format!("remaining increased from {prev} to {cur}"));
        }
        prev = cur;
    }
    Ok(())
}

#[test]
fn budget_exhaustion_is_stable_after_zero() -> Result<(), String> {
    let mut b = StepBudget::new(2);
    b.try_take().map_err(|e| e.to_string())?;
    b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(b.remaining(), 0)?;
    for _ in 0..10 {
        let taken = b.try_take().map_err(|e| e.to_string())?;
        ensure_equal(taken, false)?;
        ensure_equal(b.remaining(), 0)?;
    }
    Ok(())
}

#[test]
fn engine_signal_finished_with_null_value() -> Result<(), String> {
    let signal = EngineSignal::Finished(SlotValue::Null, Taint::Clean);
    if let EngineSignal::Finished(value, taint) = signal {
        ensure_equal(value, SlotValue::Null)?;
        ensure_equal(taint, Taint::Clean)
    } else {
        Err("expected Finished variant".into())
    }
}

#[test]
fn engine_signal_finished_with_derived_from_secret_taint() -> Result<(), String> {
    let signal = EngineSignal::Finished(SlotValue::I64(0), Taint::DerivedFromSecret);
    if let EngineSignal::Finished(_, taint) = signal {
        ensure_equal(taint, Taint::DerivedFromSecret)
    } else {
        Err("expected Finished variant".into())
    }
}

#[test]
fn engine_signal_clone_preserves_variant_and_data() -> Result<(), String> {
    let original = EngineSignal::Finished(SlotValue::Bool(false), Taint::Secret);
    let cloned = original.clone();
    ensure_equal(cloned, original)?;

    let continue_orig = EngineSignal::Continue;
    let continue_clone = continue_orig.clone();
    ensure_equal(continue_clone, EngineSignal::Continue)?;

    let exhausted_orig = EngineSignal::StepBudgetExhausted;
    let exhausted_clone = exhausted_orig.clone();
    ensure_equal(exhausted_clone, EngineSignal::StepBudgetExhausted)
}

#[test]
fn engine_signal_all_suspension_variants_are_distinct() -> Result<(), String> {
    let action = EngineSignal::AwaitingAction;
    let wait = EngineSignal::AwaitingWait;
    let ask = EngineSignal::AwaitingAsk;

    ensure_equal(action != wait, true)?;
    ensure_equal(action != ask, true)?;
    ensure_equal(wait != ask, true)?;

    ensure_equal(action.clone(), EngineSignal::AwaitingAction)?;
    ensure_equal(wait.clone(), EngineSignal::AwaitingWait)?;
    ensure_equal(ask.clone(), EngineSignal::AwaitingAsk)
}

#[test]
fn engine_signal_debug_format_all_variants() -> Result<(), String> {
    ensure_equal(
        format!("{:?}", EngineSignal::Continue).contains("Continue"),
        true,
    )?;
    ensure_equal(
        format!("{:?}", EngineSignal::StepBudgetExhausted).contains("StepBudgetExhausted"),
        true,
    )?;
    ensure_equal(
        format!("{:?}", EngineSignal::AwaitingWait).contains("AwaitingWait"),
        true,
    )?;
    ensure_equal(
        format!("{:?}", EngineSignal::AwaitingAsk).contains("AwaitingAsk"),
        true,
    )?;
    let finished_debug = format!(
        "{:?}",
        EngineSignal::Finished(SlotValue::I64(1), Taint::Clean)
    );
    ensure_equal(finished_debug.contains("Finished"), true)
}

#[test]
fn budget_try_take_on_exactly_max_step_budget_succeeds() -> Result<(), String> {
    let mut b = StepBudget::new(MAX_STEP_BUDGET);
    let taken = b.try_take().map_err(|e| e.to_string())?;
    ensure_equal(taken, true)?;
    ensure_equal(b.remaining(), MAX_STEP_BUDGET.saturating_sub(1))
}

proptest::proptest! {
    #[test]
    fn property_step_budget_new_clamp(v: u64) {
        use proptest::prop_assert_eq;
        let budget = StepBudget::new(v);
        let expected = v.min(MAX_STEP_BUDGET);
        prop_assert_eq!(budget.remaining(), expected, "new({}) should clamp to {}", v, expected);
    }
}

proptest::proptest! {
    #[test]
    fn property_try_take_count(initial: u64, n: u64) {
        use proptest::prop_assert_eq;
        let mut budget = StepBudget::new(initial);
        let clamped_initial = initial.min(MAX_STEP_BUDGET);
        let mut true_count = 0u64;
        for _ in 0..n {
            match budget.try_take() {
                Ok(true) => { true_count = true_count.checked_add(1).ok_or_else(|| proptest::test_runner::TestCaseError::fail("counter overflow"))?; }
                Ok(false) => { break; }
                Err(e) => return Err(proptest::test_runner::TestCaseError::fail(format!("try_take failed: {e:?}"))),
            }
        }
        prop_assert_eq!(true_count, n.min(clamped_initial));
        prop_assert_eq!(budget.remaining(), clamped_initial.saturating_sub(true_count));
    }
}

#[test]
fn engine_error_budget_parse_display() {
    let err = crate::errors::EngineError::BudgetParse {
        reason: "invalid u64 value",
    };
    let display = format!("{}", err);
    assert!(display.contains("budget env var parse error"));
    assert!(display.contains("invalid u64 value"));
}

#[test]
fn engine_error_budget_parse_reason_only() {
    let err = crate::errors::EngineError::BudgetParse {
        reason: "custom reason",
    };
    let display = format!("{}", err);
    assert!(display.contains("custom reason"));
}

#[test]
fn step_budget_debug_format() {
    let b = StepBudget::new(100);
    let debug = format!("{:?}", b);
    assert!(debug.contains("StepBudget"));
    assert!(debug.contains("remaining"));
}

#[test]
fn engine_signal_debug_format_all_variants_exhaustive() {
    assert!(format!("{:?}", EngineSignal::Continue).contains("Continue"));
    assert!(format!("{:?}", EngineSignal::StepBudgetExhausted).contains("StepBudgetExhausted"));
    assert!(format!("{:?}", EngineSignal::AwaitingAction).contains("AwaitingAction"));
    assert!(format!("{:?}", EngineSignal::AwaitingWait).contains("AwaitingWait"));
    assert!(format!("{:?}", EngineSignal::AwaitingAsk).contains("AwaitingAsk"));
    assert!(
        format!(
            "{:?}",
            EngineSignal::Finished(SlotValue::Null, Taint::Clean)
        )
        .contains("Finished")
    );
    assert!(
        format!(
            "{:?}",
            EngineSignal::Finished(SlotValue::I64(0), Taint::Secret)
        )
        .contains("Finished")
    );
    assert!(
        format!(
            "{:?}",
            EngineSignal::Finished(SlotValue::Bool(true), Taint::DerivedFromSecret)
        )
        .contains("Finished")
    );
}

#[test]
fn step_budget_try_take_saturating_sub() {
    let mut b = StepBudget::new(1);
    let result = b.try_take();
    assert_eq!(result, Ok(true));
    let result2 = b.try_take();
    assert_eq!(result2, Ok(false));
    assert_eq!(b.remaining(), 0);
}

#[test]
fn engine_signal_equality() {
    let s1 = EngineSignal::Continue;
    let s2 = EngineSignal::Continue;
    assert_eq!(s1, s2);

    let f1 = EngineSignal::Finished(SlotValue::I64(42), Taint::Clean);
    let f2 = EngineSignal::Finished(SlotValue::I64(42), Taint::Clean);
    assert_eq!(f1, f2);

    let f3 = EngineSignal::Finished(SlotValue::I64(42), Taint::Secret);
    assert_ne!(f1, f3);
}

#[test]
fn drive_budget_replays_tlc_consumption() -> Result<(), String> {
    let fixture = include_str!("../../../tests/fixtures/drive_budget.txt");
    let rows: Vec<_> = fixture.lines().collect();
    ensure_equal(rows.len(), 48)?;
    let mut seen = std::collections::BTreeSet::new();
    for group in rows.chunks_exact(4) {
        let mut first = group.first().ok_or("empty trace")?.split('|');
        let mode = first.next().ok_or("missing mode")?;
        let input = first.next().ok_or("missing input")?;
        if !seen.insert((mode, input)) {
            return Err("duplicate budget trace".into());
        }
        let parse = |s: &str| s.parse::<u64>().map_err(|e| e.to_string());
        let initial = parse(input)?;
        let mut budget = match mode {
            "Construct" => StepBudget::new(initial),
            "Raw" => StepBudget { remaining: initial },
            _ => return Err("unexpected budget mode".into()),
        };
        for (turn, row) in group.iter().enumerate() {
            let mut fields = row.split('|');
            let [
                Some(kind),
                Some(value),
                Some(index),
                Some(before),
                Some(result),
                Some(after),
                None,
            ] = std::array::from_fn(|_| fields.next())
            else {
                return Err(format!("malformed budget row: {row}"));
            };
            ensure_equal((kind, value), (mode, input))?;
            ensure_equal(index.parse::<usize>().map_err(|e| e.to_string())?, turn)?;
            ensure_equal(budget.remaining(), parse(before)?)?;
            let actual = match budget.try_take() {
                Ok(true) => "Taken",
                Ok(false) => "Exhausted",
                Err(crate::errors::EngineError::StepCounterOverflow) => "Overflow",
                Err(error) => return Err(error.to_string()),
            };
            ensure_equal((actual, budget.remaining()), (result, parse(after)?))?;
        }
    }
    Ok(())
}
