// This file MUST be reviewed against `crates/vb_core/src/value/taint.rs:16-22`
// (Taint enum) and `crates/vb_core/src/value/taint.rs:75-91` (`join_taint`)
// Production `crates/vb_core/src/value/taint.rs:16-22`
// Production `crates/vb_core/src/value/taint.rs:75-91`
#![forbid(unsafe_code)]
#![allow(dead_code)]

// Verbatim copy of crates/vb_core/src/value/taint.rs:16-22
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
#[non_exhaustive]
pub enum Taint {
    Clean = 0,
    DerivedFromSecret = 1,
    Secret = 2,
    Random = 3,
    TimeDependent = 4,
}

// `value/taint.rs:76-82` and `value/taint.rs:83-89` use inside `join_taint`.
pub fn taint_rank(self_: Taint) -> u8 {
    match self_ {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
    }
}

// Verbatim copy of crates/vb_core/src/value/taint.rs:75-91 (`join_taint`)
#[must_use]
pub fn join_taint(a: Taint, b: Taint) -> Taint {
    let a_disc: u8 = match a {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
    };
    let b_disc: u8 = match b {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
    };
    if a_disc >= b_disc {
        a
    } else {
        b
    }
}


pub fn join_many(taints: &[Taint]) -> Taint {
    let mut result = Taint::Clean;
    for &t in taints {
        result = join_taint(result, t);
    }
    result
}

pub fn is_commutative(a: Taint, b: Taint) -> bool {
    join_taint(a, b) == join_taint(b, a)
}

pub fn is_associative(a: Taint, b: Taint, c: Taint) -> bool {
    join_taint(join_taint(a, b), c) == join_taint(a, join_taint(b, c))
}

pub fn is_idempotent(a: Taint) -> bool {
    join_taint(a, a) == a
}

pub fn has_identity(a: Taint) -> bool {
    join_taint(a, Taint::Clean) == a
}

pub fn secret_never_downgrades() -> bool {
    join_taint(Taint::Clean, Taint::Secret) == Taint::Secret
}

pub fn derived_never_downgrades() -> bool {
    join_taint(Taint::Clean, Taint::DerivedFromSecret) == Taint::DerivedFromSecret
}

pub fn all_lattice_laws(a: Taint, b: Taint, c: Taint) -> bool {
    is_commutative(a, b)
        && is_associative(a, b, c)
        && is_idempotent(a)
        && has_identity(a)
        && secret_never_downgrades()
        && derived_never_downgrades()
}
