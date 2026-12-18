use vstd::prelude::*;
#[path = "../../crates/vb_core/src/value/taint.rs"]
mod production;

verus! {

pub open spec fn taint_rank(t: production::Taint) -> nat {
    match t {
        production::Taint::Clean => 0,
        production::Taint::DerivedFromSecret => 1,
        production::Taint::Secret => 2,
        production::Taint::Random => 3,
        production::Taint::TimeDependent => 4,
    }
}

pub proof fn rank_ordering()
    ensures
        taint_rank(production::Taint::Clean) < taint_rank(production::Taint::DerivedFromSecret),
        taint_rank(production::Taint::DerivedFromSecret) < taint_rank(production::Taint::Secret),
        taint_rank(production::Taint::Secret) < taint_rank(production::Taint::Random),
        taint_rank(production::Taint::Random) < taint_rank(production::Taint::TimeDependent),
{
}

pub fn associative(a: production::Taint, b: production::Taint, c: production::Taint) -> (out: (
    production::Taint,
    production::Taint,
))
    ensures
        out.0 == out.1,
{
    let ab = production::join_taint(a, b);
    let bc = production::join_taint(b, c);
    (production::join_taint(ab, c), production::join_taint(a, bc))
}

pub fn commutative(a: production::Taint, b: production::Taint) -> (out: (
    production::Taint,
    production::Taint,
))
    ensures
        out.0 == out.1,
{
    (production::join_taint(a, b), production::join_taint(b, a))
}

pub fn idempotent(a: production::Taint) -> (out: production::Taint)
    ensures
        out == a,
{
    production::join_taint(a, a)
}

pub fn identity(a: production::Taint) -> (out: (production::Taint, production::Taint))
    ensures
        out.0 == a,
        out.1 == a,
{
    (
        production::join_taint(a, production::Taint::Clean),
        production::join_taint(production::Taint::Clean, a),
    )
}

pub fn never_downgrades(a: production::Taint, b: production::Taint) -> (out: production::Taint)
    ensures
        taint_rank(out) >= taint_rank(a),
        taint_rank(out) >= taint_rank(b),
{
    production::join_taint(a, b)
}

pub fn least_upper_bound(
    a: production::Taint,
    b: production::Taint,
    upper: production::Taint,
) -> (out: production::Taint)
    requires
        taint_rank(a) <= taint_rank(upper),
        taint_rank(b) <= taint_rank(upper),
    ensures
        taint_rank(out) <= taint_rank(upper),
{
    production::join_taint(a, b)
}

pub fn time_dependent_is_top(a: production::Taint) -> (out: (production::Taint, production::Taint))
    ensures
        out.0 == production::Taint::TimeDependent,
        out.1 == production::Taint::TimeDependent,
{
    (
        production::join_taint(a, production::Taint::TimeDependent),
        production::join_taint(production::Taint::TimeDependent, a),
    )
}

pub fn clean_secret_preserves_secret() -> (out: production::Taint)
    ensures
        out == production::Taint::Secret,
{
    production::join_taint(production::Taint::Clean, production::Taint::Secret)
}

pub fn clean_derived_preserves_derived() -> (out: production::Taint)
    ensures
        out == production::Taint::DerivedFromSecret,
{
    production::join_taint(production::Taint::Clean, production::Taint::DerivedFromSecret)
}

} // verus!
