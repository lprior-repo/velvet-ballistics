# VB-144: integer division overflow in the evaluator proof

The nightly Kani harness `kani_div_i64_min_neg_one` failed at `6f951a075`
because it expected `InvalidCompiledWorkflow { .. }`. In `8d938f63d`,
`eval_div` in `crates/vb_core/src/engine/expr_eval/ops.rs` started mapping
numeric overflow to the dedicated `EngineError::IntegerOverflow` variant.
The operands are valid; only their quotient is outside the range of `i64`.

The replacement in `bfdcd84bd` requires that exact variant, not merely any
error. It still rejects a successful result, the previous workflow error,
and division by zero. Both assertions, the real evaluator call on
`i64::MIN` and `-1`, and the unwind and store settings are preserved.
The neighboring zero-divisor and successful-quotient proofs are unchanged.

Kani verified the corrected harness. The native tests
`div_i64_min_div_neg_one_returns_overflow_not_division_by_zero`,
`div_by_zero_still_returns_division_by_zero_error`, and
`integer_division_on_stack` also passed with all features enabled.

## Reproducing the successful quotient proof

At `ac1d79356`, Kani 0.69.0 and CBMC 6.11.0 with Z3 verified the
nonzero-divisor harness in 32 seconds. Of 9,840 checks, 553 were
unreachable and none failed. The command overrides the unwind bound
for this run only and keeps unwinding assertions enabled.

```sh
cargo kani --lib -p vb_core --all-features -Z stubbing -Z unstable-options \
  --harness-timeout 600s --harness kani_div_by_nonzero_succeeds \
  --unwind 5 --cbmc-args --z3
```
