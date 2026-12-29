#[path = "../../crates/vb_core/src/engine/expression_failure/failure_kind.rs"]
mod failure_kind;
use failure_kind::FailureKind;
use vstd::prelude::*;
use vstd::arithmetic::div_mod::{lemma_div_is_strictly_smaller, lemma_div_pos_is_pos, lemma_div_nonincreasing};

verus! {

// None is a failed checked operation, never an in-range arithmetic result.
fn classify(value: Option<i64>) -> (ordinary: bool)
    ensures ordinary == value.is_none(),
{
    match value {
        Some(_) => false,
        None => failure_kind::ordinary_expression(FailureKind::IntegerOverflow),
    }
}

fn signed_bounds(a: i64, b: i64) -> (out: (bool, bool, bool))
    ensures
        out.0 == !(i64::MIN as int <= a as int + b as int <= i64::MAX as int),
        out.1 == !(i64::MIN as int <= a as int - b as int <= i64::MAX as int),
        out.2 == !(i64::MIN as int <= a as int * b as int <= i64::MAX as int),
{
    (classify(a.checked_add(b)), classify(a.checked_sub(b)), classify(a.checked_mul(b)))
}

fn quotient(a: i64, b: i64) -> (ordinary: bool)
    ensures ordinary == (b == 0 || (a == i64::MIN && b == -1)),
{
    if b == 0 {
        failure_kind::ordinary_expression(FailureKind::DivisionByZero)
    } else {
        proof {
            let x = if a < 0 { -(a as int) } else { a as int };
            let d = if b < 0 { -(b as int) } else { b as int };
            lemma_div_pos_is_pos(x, d);
            lemma_div_nonincreasing(x, d);
            if x > 0 && d > 1 { lemma_div_is_strictly_smaller(x, d); }
            if d == 1 { vstd::arithmetic::div_mod::lemma_div_basics_2(x); }
        }
        classify(a.checked_div(b))
    }
}

fn lane(first_success: bool, eval: bool, kind: FailureKind) -> (advance: bool)
    ensures
        advance == (first_success && eval && kind != FailureKind::Fatal),
        kind == FailureKind::IntegerOverflow ==> advance == (first_success && eval),
        kind == FailureKind::DivisionByZero ==> advance == (first_success && eval),
{
    first_success && eval && failure_kind::ordinary_expression(kind)
}
} // verus!
