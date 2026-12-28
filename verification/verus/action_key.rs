#[path = "../../crates/vb_core/src/action/key_round.rs"]
mod key_round;

use vstd::prelude::*;

verus! {

pub open spec fn wrap(value: int) -> int {
    value % 0x1_0000_0000_0000_0000_0000_0000_0000_0000int
}

pub proof fn near_multiples_differ(k1: int, k2: int, s1: int, s2: int, a1: int, a2: int, base: int, p: int)
    requires
        k1 == wrap(base + a1),
        k2 == wrap(base + a2),
        0 <= a1 < 0x1_0000,
        0 <= a2 < 0x1_0000,
        0 <= s1 < 0x1_0000,
        0 <= s2 < 0x1_0000,
        0x1_0000 <= p < 0x1_0000_0000_0000_0000,
        a1 != a2 || s1 != s2,
    ensures
        wrap(k1 * p + s1) != wrap(k2 * p + s2),
{
    let m = 0x1_0000_0000_0000_0000_0000_0000_0000_0000int;
    let r1 = k1 * p + s1;
    let r2 = k2 * p + s2;
    if r1 % m == r2 % m {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(base + a1, m);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(base + a2, m);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(r1, m);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(r2, m);
        let q = (base + a1) / m - (base + a2) / m;
        let t = r1 / m - r2 / m;
        assert(k1 - k2 == (a1 - a2) - m * q) by (nonlinear_arith)
            requires
                base + a1 == m * ((base + a1) / m) + k1,
                base + a2 == m * ((base + a2) / m) + k2,
                q == (base + a1) / m - (base + a2) / m;
        assert(r1 - r2 == m * t) by (nonlinear_arith)
            requires
                r1 == m * (r1 / m) + r1 % m,
                r2 == m * (r2 / m) + r2 % m,
                r1 % m == r2 % m,
                t == r1 / m - r2 / m;
        assert((k1 - k2) * p == (a1 - a2) * p - m * (q * p)) by (nonlinear_arith)
            requires k1 - k2 == (a1 - a2) - m * q;
        assert(k1 * p - k2 * p == (k1 - k2) * p) by (nonlinear_arith);
        let d = (a1 - a2) * p + (s1 - s2);
        let u = t + q * p;
        assert(d == m * u) by (nonlinear_arith)
            requires d == m * t + m * (q * p), u == t + q * p;
        assert(-0x1_0000 * p < (a1 - a2) * p < 0x1_0000 * p) by (nonlinear_arith)
            requires -0x1_0000 < a1 - a2 < 0x1_0000, p > 0;
        assert(-m < d < m);
        assert(u == 0) by (nonlinear_arith)
            requires d == m * u, -m < d < m, m > 0;
        assert(d == 0);
        assert(a1 == a2) by (nonlinear_arith)
            requires (a1 - a2) * p + (s1 - s2) == 0, -0x1_0000 < s1 - s2 < 0x1_0000, p >= 0x1_0000;
    }
}

/// Two calls of one run attempt with one sequence number: a different step or a
/// different action always gives a different key.
pub fn one_sequence_number_never_shares_a_key(
    prefix: u128,
    action_multiplier: u128,
    first: (u16, u16),
    second: (u16, u16),
) -> (out: (u128, u128))
    requires
        first != second,
    ensures
        out.0 != out.1,
{
    let a = key_round::absorb(prefix, action_multiplier, first.0 as u128);
    let b = key_round::absorb(prefix, action_multiplier, second.0 as u128);
    let x = key_round::absorb(a, key_round::STEP_MULTIPLIER, first.1 as u128);
    let y = key_round::absorb(b, key_round::STEP_MULTIPLIER, second.1 as u128);
    proof {
        near_multiples_differ(
            a as int, b as int, first.1 as int, second.1 as int, first.0 as int, second.0 as int,
            prefix as int * action_multiplier as int, key_round::STEP_MULTIPLIER as int,
        );
    }
    (x, y)
}

}
