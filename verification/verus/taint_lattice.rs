// which itself mirrors `crates/vb_core/src/value/taint.rs:16-22` (the
// production `Taint` enum) and `crates/vb_core/src/value/taint.rs:75-91`
//   (mirrors `crates/vb_core/src/value/taint.rs:16-22` and `:36-54`).
use vstd::prelude::*;

verus! {

#[path = "extern_taint_lattice.rs"]
mod production;

// verbatim copy of `crates/vb_core/src/value/taint.rs:16-22`). The mirror
#[verifier::external_type_specification]
pub struct ExTaint(production::Taint);

// The rank ordering mirrors production `crates/vb_core/src/value/taint.rs:16-22`:
pub open spec fn spec_rank(t: production::Taint) -> nat {
    match t {
        production::Taint::Clean => 0,
        production::Taint::DerivedFromSecret => 1,
        production::Taint::Secret => 2,
        production::Taint::Random => 3,
        production::Taint::TimeDependent => 4,
    }
}

pub open spec fn spec_join_taint(a: production::Taint, b: production::Taint) -> production::Taint {
    if spec_rank(a) >= spec_rank(b) {
        a
    } else {
        b
    }
}

pub open spec fn spec_join_many(s: Seq<production::Taint>) -> production::Taint
    decreases s.len(),
{
    if s.len() == 0 {
        production::Taint::Clean
    } else {
        spec_join_taint(s[0], spec_join_many(s.skip(1)))
    }
}

pub assume_specification[ production::taint_rank ](self_: production::Taint) -> (r: u8)
    ensures
        r as nat == spec_rank(self_),
;

pub assume_specification[ production::join_taint ](
    a: production::Taint,
    b: production::Taint,
) -> (r: production::Taint)
    ensures
        r == spec_join_taint(a, b),
        spec_rank(r) >= spec_rank(a),
        spec_rank(r) >= spec_rank(b),
;

pub assume_specification[ production::join_many ](taints: &[production::Taint]) -> (r:
    production::Taint)
    ensures
        r == spec_join_many(taints@),
        taints@.len() == 0 ==> r == production::Taint::Clean,
        forall|i: int| #![auto] 0 <= i < taints@.len() ==> spec_rank(r) >= spec_rank(taints@[i]),
;

pub assume_specification[ production::is_commutative ](
    a: production::Taint,
    b: production::Taint,
) -> (r: bool)
    ensures
        r == (spec_join_taint(a, b) == spec_join_taint(b, a)),
;

pub assume_specification[ production::is_associative ](
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
) -> (r: bool)
    ensures
        r == (spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(
            a,
            spec_join_taint(b, c),
        )),
;

pub assume_specification[ production::is_idempotent ](a: production::Taint) -> (r: bool)
    ensures
        r == (spec_join_taint(a, a) == a),
;

pub assume_specification[ production::has_identity ](a: production::Taint) -> (r: bool)
    ensures
        r == (spec_join_taint(a, production::Taint::Clean) == a),
;

pub assume_specification[ production::secret_never_downgrades ]() -> (r: bool)
    ensures
        r == (spec_join_taint(production::Taint::Clean, production::Taint::Secret)
            == production::Taint::Secret),
;

pub assume_specification[ production::derived_never_downgrades ]() -> (r: bool)
    ensures
        r == (spec_join_taint(production::Taint::Clean, production::Taint::DerivedFromSecret)
            == production::Taint::DerivedFromSecret),
;

pub assume_specification[ production::all_lattice_laws ](
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
) -> (r: bool)
    ensures
        r == (spec_join_taint(a, b) == spec_join_taint(b, a) && spec_join_taint(
            spec_join_taint(a, b),
            c,
        ) == spec_join_taint(a, spec_join_taint(b, c)) && spec_join_taint(a, a) == a
            && spec_join_taint(a, production::Taint::Clean) == a && spec_join_taint(
            production::Taint::Clean,
            production::Taint::Secret,
        ) == production::Taint::Secret && spec_join_taint(
            production::Taint::Clean,
            production::Taint::DerivedFromSecret,
        ) == production::Taint::DerivedFromSecret),
;

// which mirrors `crates/vb_core/src/value/taint.rs:75-91`)
pub exec fn wrapper_join_taint(a: production::Taint, b: production::Taint) -> (r: production::Taint)
    ensures
        r == spec_join_taint(a, b),
        spec_rank(r) >= spec_rank(a),
        spec_rank(r) >= spec_rank(b),
{
    let r = production::join_taint(a, b);
    assert(r == spec_join_taint(a, b));
    r
}

pub exec fn wrapper_join_many(taints: &[production::Taint]) -> (r: production::Taint)
    ensures
        r == spec_join_many(taints@),
        taints@.len() == 0 ==> r == production::Taint::Clean,
        forall|i: int| #![auto] 0 <= i < taints@.len() ==> spec_rank(r) >= spec_rank(taints@[i]),
{
    let r = production::join_many(taints);
    assert(r == spec_join_many(taints@));
    r
}

pub exec fn wrapper_rank(self_: production::Taint) -> (r: u8)
    ensures
        r as nat == spec_rank(self_),
{
    let r = production::taint_rank(self_);
    assert(r as nat == spec_rank(self_));
    r
}

pub exec fn wrapper_is_idempotent(a: production::Taint) -> (r: bool)
    ensures
        r == (spec_join_taint(a, a) == a),
{
    let r = production::is_idempotent(a);
    assert(r == (spec_join_taint(a, a) == a));
    r
}

pub exec fn wrapper_has_identity(a: production::Taint) -> (r: bool)
    ensures
        r == (spec_join_taint(a, production::Taint::Clean) == a),
{
    let r = production::has_identity(a);
    assert(r == (spec_join_taint(a, production::Taint::Clean) == a));
    r
}

pub exec fn wrapper_is_commutative(a: production::Taint, b: production::Taint) -> (r: bool)
    ensures
        r == (spec_join_taint(a, b) == spec_join_taint(b, a)),
{
    let r = production::is_commutative(a, b);
    assert(r == (spec_join_taint(a, b) == spec_join_taint(b, a)));
    r
}

pub exec fn wrapper_is_associative(
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
) -> (r: bool)
    ensures
        r == (spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(
            a,
            spec_join_taint(b, c),
        )),
{
    let r = production::is_associative(a, b, c);
    assert(r == (spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(
        a,
        spec_join_taint(b, c),
    )));
    r
}

pub exec fn wrapper_secret_never_downgrades() -> (r: bool)
    ensures
        r == (spec_join_taint(production::Taint::Clean, production::Taint::Secret)
            == production::Taint::Secret),
{
    let r = production::secret_never_downgrades();
    assert(r == (spec_join_taint(production::Taint::Clean, production::Taint::Secret)
        == production::Taint::Secret));
    r
}

pub exec fn wrapper_derived_never_downgrades() -> (r: bool)
    ensures
        r == (spec_join_taint(production::Taint::Clean, production::Taint::DerivedFromSecret)
            == production::Taint::DerivedFromSecret),
{
    let r = production::derived_never_downgrades();
    assert(r == (spec_join_taint(production::Taint::Clean, production::Taint::DerivedFromSecret)
        == production::Taint::DerivedFromSecret));
    r
}

pub exec fn wrapper_all_lattice_laws(
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
) -> (r: bool)
    ensures
        r == (spec_join_taint(a, b) == spec_join_taint(b, a) && spec_join_taint(
            spec_join_taint(a, b),
            c,
        ) == spec_join_taint(a, spec_join_taint(b, c)) && spec_join_taint(a, a) == a
            && spec_join_taint(a, production::Taint::Clean) == a && spec_join_taint(
            production::Taint::Clean,
            production::Taint::Secret,
        ) == production::Taint::Secret && spec_join_taint(
            production::Taint::Clean,
            production::Taint::DerivedFromSecret,
        ) == production::Taint::DerivedFromSecret),
{
    let r = production::all_lattice_laws(a, b, c);
    assert(r == (spec_join_taint(a, b) == spec_join_taint(b, a) && spec_join_taint(
        spec_join_taint(a, b),
        c,
    ) == spec_join_taint(a, spec_join_taint(b, c)) && spec_join_taint(a, a) == a && spec_join_taint(
        a,
        production::Taint::Clean,
    ) == a && spec_join_taint(production::Taint::Clean, production::Taint::Secret)
        == production::Taint::Secret && spec_join_taint(
        production::Taint::Clean,
        production::Taint::DerivedFromSecret,
    ) == production::Taint::DerivedFromSecret));
    r
}

pub proof fn lemma_rank_ordering()
    ensures
        spec_rank(production::Taint::Clean) < spec_rank(production::Taint::DerivedFromSecret),
        spec_rank(production::Taint::DerivedFromSecret) < spec_rank(production::Taint::Secret),
        spec_rank(production::Taint::Secret) < spec_rank(production::Taint::Random),
        spec_rank(production::Taint::Random) < spec_rank(production::Taint::TimeDependent),
{
    assert(spec_rank(production::Taint::Clean) < spec_rank(production::Taint::DerivedFromSecret))
        by (compute);
    assert(spec_rank(production::Taint::DerivedFromSecret) < spec_rank(production::Taint::Secret))
        by (compute);
    assert(spec_rank(production::Taint::Secret) < spec_rank(production::Taint::Random))
        by (compute);
    assert(spec_rank(production::Taint::Random) < spec_rank(production::Taint::TimeDependent))
        by (compute);
}

pub proof fn lemma_join_selects_left_when_rank_ge(a: production::Taint, b: production::Taint)
    requires
        spec_rank(a) >= spec_rank(b),
    ensures
        spec_join_taint(a, b) == a,
{
}

pub proof fn lemma_join_selects_right_when_rank_lt(a: production::Taint, b: production::Taint)
    requires
        spec_rank(a) < spec_rank(b),
    ensures
        spec_join_taint(a, b) == b,
{
}

pub proof fn lemma_join_associative(
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
)
    ensures
        spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(a, spec_join_taint(b, c)),
{
    assert(spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(a, spec_join_taint(b, c)))
        by (compute);
}

pub proof fn lemma_join_commutative(a: production::Taint, b: production::Taint)
    ensures
        spec_join_taint(a, b) == spec_join_taint(b, a),
{
    assert(spec_join_taint(a, b) == spec_join_taint(b, a)) by (compute);
}

pub proof fn lemma_join_idempotent(a: production::Taint)
    ensures
        spec_join_taint(a, a) == a,
{
    assert(spec_join_taint(a, a) == a) by (compute);
}

pub proof fn lemma_join_identity(a: production::Taint)
    ensures
        spec_join_taint(a, production::Taint::Clean) == a,
        spec_join_taint(production::Taint::Clean, a) == a,
{
    assert(spec_join_taint(a, production::Taint::Clean) == a) by (compute);
    assert(spec_join_taint(production::Taint::Clean, a) == a) by (compute);
}

pub proof fn lemma_time_dependent_top(a: production::Taint)
    ensures
        spec_join_taint(a, production::Taint::TimeDependent) == production::Taint::TimeDependent,
        spec_join_taint(production::Taint::TimeDependent, a) == production::Taint::TimeDependent,
{
    assert(spec_join_taint(a, production::Taint::TimeDependent) == production::Taint::TimeDependent)
        by (compute);
    assert(spec_join_taint(production::Taint::TimeDependent, a) == production::Taint::TimeDependent)
        by (compute);
}

pub proof fn lemma_derived_never_downgrades(a: production::Taint)
    requires
        spec_rank(a) >= spec_rank(production::Taint::DerivedFromSecret),
    ensures
        spec_rank(spec_join_taint(a, production::Taint::DerivedFromSecret)) >= spec_rank(
            production::Taint::DerivedFromSecret,
        ),
        spec_rank(spec_join_taint(production::Taint::DerivedFromSecret, a)) >= spec_rank(
            production::Taint::DerivedFromSecret,
        ),
{
    assert(spec_rank(spec_join_taint(a, production::Taint::DerivedFromSecret)) >= spec_rank(
        production::Taint::DerivedFromSecret,
    )) by (compute);
    assert(spec_rank(spec_join_taint(production::Taint::DerivedFromSecret, a)) >= spec_rank(
        production::Taint::DerivedFromSecret,
    )) by (compute);
}

pub proof fn lemma_join_never_downgrades_left(a: production::Taint, b: production::Taint)
    ensures
        spec_rank(spec_join_taint(a, b)) >= spec_rank(a),
{
    assert(spec_rank(spec_join_taint(a, b)) >= spec_rank(a)) by (compute);
}

pub proof fn lemma_join_never_downgrades_right(a: production::Taint, b: production::Taint)
    ensures
        spec_rank(spec_join_taint(a, b)) >= spec_rank(b),
{
    assert(spec_rank(spec_join_taint(a, b)) >= spec_rank(b)) by (compute);
}

pub proof fn lemma_all_lattice_laws(
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
)
    ensures
        spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(a, spec_join_taint(b, c)),
        spec_join_taint(a, b) == spec_join_taint(b, a),
        spec_join_taint(a, a) == a,
        spec_join_taint(a, production::Taint::Clean) == a,
        spec_join_taint(production::Taint::Clean, a) == a,
        spec_rank(spec_join_taint(a, b)) >= spec_rank(a),
        spec_rank(spec_join_taint(a, b)) >= spec_rank(b),
{
    lemma_join_associative(a, b, c);
    lemma_join_commutative(a, b);
    lemma_join_idempotent(a);
    lemma_join_identity(a);
    lemma_join_never_downgrades_left(a, b);
    lemma_join_never_downgrades_right(a, b);
}

// mirroring `crates/vb_core/src/value/taint.rs:75-91`) and asserts the spec
pub proof fn lemma_production_satisfies_all_lattice_laws(
    a: production::Taint,
    b: production::Taint,
    c: production::Taint,
)
    ensures

        spec_join_taint(a, b) == spec_join_taint(b, a),
        spec_join_taint(spec_join_taint(a, b), c) == spec_join_taint(a, spec_join_taint(b, c)),
        spec_join_taint(a, a) == a,
        spec_join_taint(a, production::Taint::Clean) == a,
        spec_join_taint(production::Taint::Clean, production::Taint::Secret)
            == production::Taint::Secret,
        spec_join_taint(production::Taint::Clean, production::Taint::DerivedFromSecret)
            == production::Taint::DerivedFromSecret,
        spec_join_taint(a, production::Taint::TimeDependent) == production::Taint::TimeDependent,
        spec_join_taint(production::Taint::TimeDependent, a) == production::Taint::TimeDependent,
{
    lemma_all_lattice_laws(a, b, c);
    lemma_time_dependent_top(a);
}

fn main() {
}

}
#[path = "taint_lattice_direct.rs"]
mod actual_taint;
