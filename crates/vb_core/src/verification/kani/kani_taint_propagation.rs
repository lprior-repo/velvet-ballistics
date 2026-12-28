#![forbid(unsafe_code)]

use crate::frame::RunFrame;
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint, carries_secret, join_taint};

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
        Taint::Random => 1,
        Taint::TimeDependent => 2,
        Taint::DerivedFromSecret => 3,
        Taint::Secret => 4,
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

#[kani::proof]
#[kani::unwind(4)]
fn kani_read_taint_no_panic() {
    let slot_count: u16 = kani::any();
    kani::assume(slot_count > 0);
    let slot_raw: u16 = kani::any();
    kani::assume(slot_raw < slot_count);
    let slot = SlotIdx::new(slot_raw);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, slot_count);
    kani::assume(frame.is_ok());
    let mut frame = frame.unwrap();

    let init_result = frame.write_slot(slot, SlotValue::Null);
    kani::assume(init_result.is_ok());

    let result = frame.read_taint(slot);
    kani::assert(result.is_ok(), "read_taint with valid idx returns Ok");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_write_taint_no_panic() {
    let slot_count: u16 = kani::any();
    kani::assume(slot_count > 0);
    let slot_raw: u16 = kani::any();
    kani::assume(slot_raw < slot_count);
    let slot = SlotIdx::new(slot_raw);
    let taint_raw = kani::any::<u8>();
    let taint = taint_from_u8(taint_raw);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, slot_count);
    kani::assume(frame.is_ok());
    let mut frame = frame.unwrap();

    let init_result = frame.write_slot(slot, SlotValue::Null);
    kani::assume(init_result.is_ok());

    let result = frame.write_taint(slot, taint);
    kani::assert(result.is_ok(), "write_taint with valid idx returns Ok");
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
fn kani_secret_is_lattice_top() {
    let a_raw = kani::any::<u8>();
    let a = taint_from_u8(a_raw);
    let result = join_taint(a, Taint::Secret);
    kani::assert(
        result == Taint::Secret,
        "a value joined with a secret is a secret",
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
fn kani_a_join_carries_a_secret_exactly_when_an_operand_does() {
    let a = taint_from_u8(kani::any());
    let b = taint_from_u8(kani::any());
    kani::assert(
        carries_secret(join_taint(a, b)) == (carries_secret(a) || carries_secret(b)),
        "a join is refused as a secret exactly when an operand is",
    );
    kani::cover(
        a == Taint::DerivedFromSecret && b == Taint::Random,
        "a derived secret meets a random value",
    );
}
