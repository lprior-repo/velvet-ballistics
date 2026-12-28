#![forbid(unsafe_code)]

use crate::frame::{read_taint_cell, write_taint_cell};
use crate::ids::SlotIdx;
use crate::value::{SlotCell, SlotValue, Taint, join_taint};

fn taint_from_u8(v: u8) -> Taint {
    match v % 5 {
        0 => Taint::Clean,
        1 => Taint::DerivedFromSecret,
        2 => Taint::Secret,
        3 => Taint::Random,
        _ => Taint::TimeDependent,
    }
}

fn taint_discriminant(t: Taint) -> u8 {
    match t {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
    }
}

fn taint_lte(a: Taint, b: Taint) -> bool {
    taint_discriminant(a) <= taint_discriminant(b)
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_join_taint_ge_first_arg() {
    let a_raw = kani::any::<u8>();
    let b_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let b = taint_from_u8(b_raw);
    let result = join_taint(a, b);
    kani::assert(taint_lte(a, result), "join_taint(a, b) >= a");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_join_taint_ge_second_arg() {
    let a_raw = kani::any::<u8>();
    let b_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let b = taint_from_u8(b_raw);
    let result = join_taint(a, b);
    kani::assert(taint_lte(b, result), "join_taint(a, b) >= b");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_join_taint_idempotent() {
    let a_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let result = join_taint(a, a);
    kani::assert(result == a, "join_taint(a, a) == a");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_join_taint_commutative() {
    let a_raw = kani::any::<u8>();
    let b_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let b = taint_from_u8(b_raw);
    let result_ab = join_taint(a, b);
    let result_ba = join_taint(b, a);
    kani::assert(
        result_ab == result_ba,
        "join_taint(a, b) == join_taint(b, a)",
    );
}

// Exercise the same cell decisions as RunFrame without allocating a symbolic
// frame. A valid slot can hold any value and any of the five taints.
#[kani::proof]
#[kani::unwind(2)]
fn kani_read_taint_no_panic() {
    let slot = SlotIdx::new(kani::any());
    let expected = taint_from_u8(kani::any());
    let cell = SlotCell::value(kani::any::<SlotValue>(), expected);
    let result = read_taint_cell(slot, Some(cell.is_initialized()), cell.taint());
    assert!(matches!(result, Ok(actual) if actual == expected));
}

#[kani::proof]
fn kani_write_taint_no_panic() {
    let slot = SlotIdx::new(kani::any());
    let first = taint_from_u8(kani::any());
    let second = taint_from_u8(kani::any());
    let mut marker = Taint::Clean;
    // A rewrite must replace the old marker, not join it with the new one.
    assert!(write_taint_cell(slot, Some(true), Some(&mut marker), first).is_ok());
    assert_eq!(marker, first);
    assert!(write_taint_cell(slot, Some(true), Some(&mut marker), second).is_ok());
    assert_eq!(marker, second);
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_join_taint_associative() {
    let a_raw = kani::any::<u8>();
    let b_raw = kani::any::<u8>();
    let c_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let b = taint_from_u8(b_raw);
    let c = taint_from_u8(c_raw);
    let ab_c = join_taint(join_taint(a, b), c);
    let a_bc = join_taint(a, join_taint(b, c));
    kani::assert(
        ab_c == a_bc,
        "join_taint(join_taint(a, b), c) == join_taint(a, join_taint(b, c))",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_taint_lattice_transitive() {
    let a_raw = kani::any::<u8>();
    let b_raw = kani::any::<u8>();
    let c_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let b = taint_from_u8(b_raw);
    let c = taint_from_u8(c_raw);
    let ab = join_taint(a, b);
    let bc = join_taint(b, c);
    let a_lte_b = ab == b;
    let b_lte_c = bc == c;
    kani::assume(a_lte_b && b_lte_c);
    let ac = join_taint(a, c);
    kani::assert(
        ac == c,
        "transitivity: if a <= b and b <= c then join(a,c) == c",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_join_taint_monotonic() {
    let a_raw = kani::any::<u8>();
    let b_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let b = taint_from_u8(b_raw);
    let result = join_taint(a, b);
    let disc_a = taint_discriminant(a);
    let disc_b = taint_discriminant(b);
    let disc_r = taint_discriminant(result);
    kani::assert(disc_r >= disc_a, "join(a,b).disc >= a.disc");
    kani::assert(disc_r >= disc_b, "join(a,b).disc >= b.disc");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_time_dependent_is_lattice_top() {
    let a_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let result = join_taint(a, Taint::TimeDependent);
    kani::assert(
        result == Taint::TimeDependent,
        "TimeDependent absorbs all taint levels",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_clean_is_lattice_bottom() {
    let a_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let result = join_taint(a, Taint::Clean);
    kani::assert(result == a, "Clean is identity for join_taint");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_random_below_time_dependent() {
    let a_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let result = join_taint(Taint::Random, a);
    kani::assert(
        result == Taint::Random || result == Taint::TimeDependent,
        "join(Random, a) is Random or TimeDependent",
    );
}
