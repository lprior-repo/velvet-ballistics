# DST and V1 test integrity review

The test integrity scanner passes against `adee33b0b5cd52169a1f4be632decb10fd611e1c` without exceptions. The initial scan flagged 22 files where fallible helpers replaced exact assertion macros. It also flagged a relocated contract test. The scanner and justification records are unchanged.

## Reproduction

Run from the checkout with the pinned toolchain.

```sh
bash scripts/check-test-integrity.sh --self-test
bash scripts/check-test-integrity.sh --base adee33b0b
cargo test --locked -p vb_storage --lib --tests
cargo test --locked -p velvet-ballistics --test f5_example_input_shape
cargo test --locked -p velvet-ballistics-workspace-tests \
  --test master_wire_contract --test runtime_strict_resume_crash_prefix \
  --test vb_hxm0_acceptance_catalog
```

## What changed

Fallible setup and I/O still propagate errors. Test functions returning `()` make exact assertions about the resulting values. This separates failure to construct a case from a mismatch in the result.

| Area | Checks retained or added |
| --- | --- |
| Storage input tests in six files | Retained inputs, atomic submission, admission digests, queue ownership, exact failure states, budget and policy on reopen |
| Storage keys | Exact encoded bytes, order, prefix, zero identifiers, reserved status bytes and collision details |
| Queue flush, byte and failure tests | FIFO order, ownership, pending and durable rows, exact byte counters and refused operations |
| Four artifact and gate integration suites | Artifact verification, postcard bytes persisted in Fjall, envelope and event identity and frozen fixtures |
| Five policy and trim integration suites | Pin layout, policy decision persistence, trim outcomes, content digest and bytes, missing payload error |
| CLI examples | Full diagnostic text and location for malformed inputs |
| Strict workflow resume | Completion receipts, terminal rows, absence of repeated dispatch and seeded comparison to uninterrupted execution |
| Acceptance catalog | Exact PO-007 identity and executable target. A checkout with a tracker plan must contain exactly one matching entry that agrees with the fixture. Source archives can use the fixture alone. |
| Master contract | Workspace tests check the master document. A separate storage unit test checks the actual AskTimedOut wire ID and schema version without depending on repository documents. |

The scanner compares source lines. A passing scan alone cannot establish behavioral equivalence. Run the tests and independent mutation checks described in [the simulation guide](../../deterministic-simulation.md) when changing these checks.
