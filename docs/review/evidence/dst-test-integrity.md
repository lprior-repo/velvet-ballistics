# DST and V1 test integrity review proposal

**Unapplied.** The gate still fails with 23 findings. This review records the evidence for each finding. It grants no approval and adds no justification records.

The comparison starts at `adee33b0b5cd52169a1f4be632decb10fd611e1c`. The reviewed test files match `8b23ef4a1afd0345707bf1e010c26bbfc55af138`. Other work was in progress in the checkout. Recheck the diff and run the gate again if any test, helper or fixture changes.

## Reproduction

Run from the repository root with the repository toolchain.

```sh
bash scripts/check-test-integrity.sh --self-test
bash scripts/check-test-integrity.sh --base adee33b0b
cargo test --locked -p vb_storage --lib --tests
cargo test --locked -p velvet-ballistics --test f5_example_input_shape
cargo test --locked -p velvet-ballistics-workspace-tests \
  --test master_wire_contract --test runtime_strict_resume_crash_prefix \
  --test vb_hxm0_acceptance_catalog
```

The compiled scanner self-test exited 0. The comparison exited 1. The scanner in `scripts/check_test_integrity_paths.rs` counts lines with selected macro names. It cannot follow a fallible helper through a call site. In the tables, **signals** gives `removed_exact → added_exact` for each `WeakenedAssertion` finding. All 22 have `added_weak=0`. The counts describe changed source lines. For example, one helper assertion can execute many times.

**Tests** gives the number of directly declared `#[test]` functions whose names were observed passing in local test output for that file. I compared declaration names with the base, then checked those names against the workspace run for storage and CLI and the focused runs for the three workspace targets. The logs were local and are not pinned build receipts. These checks establish execution of the named cases. They do not prove equivalence of every branch or a clean release build.

## Storage unit tests

Paths below are relative to `crates/vb_storage/src/`. The input and writer tests use `test_checks.rs`. Its `compare` returns an error on inequality, and `require` returns an error on a false predicate. The tests propagate those errors. The key tests implement their own equality and inequality helpers.

| File | Signals | Tests | Base checks and replacement behavior |
| --- | ---: | ---: | --- |
| `inputs/atomic_admission_digest_tests.rs` | 35 → 0 | 9 | The old checks for hostile digest records, duplicate slots and missing authority now compare errors and retained state after rejection. The direct and queued success cases still check persistence, including cold reopen. |
| `inputs/atomic_admission_review_tests.rs` | 26 → 0 | 5 | The checks for wrong or ambiguous authority, existing rows and conflicting queue entries now propagate failures when the stored rows or reservations change unexpectedly. Matching duplicates and empty inputs still have success cases. |
| `inputs/issuance_regressions.rs` | 13 → 0 | 2 | The former sequence and digest assertions now compare the prepared sequence 0, issued sequence 1, big-endian counter bytes and rebound artifact digests. Refusal cases check the counter and records before retry. |
| `inputs/receipt_tests.rs` | 4 → 0 | 4 | Canonical digest equality across input order and distinctions by slot, type and value are now fallible checks. The tests still reject a mismatched receipt, invalid slot records and a tampered value with a recomputed checksum. |
| `inputs/submission_tests.rs` | 7 → 0 | 6 | The former no-write checks now propagate failures from the empty-state helper and from comparisons after a collision or failed commit. Retry still has to succeed. Zero run IDs, future IR versions and policy mismatches remain rejection cases. |
| `inputs/tests.rs` | 8 → 0 | 14 | Retained values, defaults and absence checks now return errors on mismatch. The tests still exercise corrupt envelopes, slot and range constraints, nullable values, workflow identity drift and redaction. |
| `keys/tests.rs` | 91 → 0 | 61 | The old equality and inequality macros became local `compare` and `different` checks. Expected key lengths, prefixes, byte encodings and distinctions remain observable. Reserved status collisions still have rejection tests. |
| `queue/writer/flush_tests.rs` | 33 → 0 | 11 | FIFO and service limits, per-run high water, shutdown ordering and payload boundaries now use fallible comparisons. Commit and barrier failures must retain the batch for retry, including an already visible event. |
| `queue/writer/queue_bytes_tests.rs` | 35 → 0 | 9 | The eight previous boundary and accounting tests still check exact serialized limits, all-or-nothing enqueue, whole-group flush and retained bytes after failure. A ninth test compares grouped flush prefixes and byte reservations across schedules. |
| `queue/writer/queue_failure_tests.rs` | 25 → 0 | 6 | The old error and accounting assertions became fallible checks on invalid run IDs, sequence overflow, shutdown precedence and the byte limit. A staging failure must keep its reservation, and partial flush must release exactly the committed bytes. |

### Relocated master contract

`DeletedTestDeclaration` in `crates/vb_storage/src/tests/run_header_and_adversarial_decode.rs` has `removed_declarations=1 added_declarations=0`. The 30 remaining tests were observed passing. The missing function `master_wire_contract_lists_ask_timed_out_kind_29` passed as a standalone test in `crates/workspace_tests/tests/master_wire_contract.rs`. Its relative include path changed with the file location. Both predicates remain intact. They require the master table entry for `AskTimedOut` at 29 and the whitespace-normalized statement that `CURRENT_SCHEMA_VERSION` remains 1.

Running only the storage package no longer exercises the document check. Include the workspace target above in release validation.

## Storage integration tests

Paths below are relative to `crates/vb_storage/tests/`. The shared equality helper in `common/comparison.rs` returns an error with caller, expected and actual values. The historical layout and blob cases have separate local checks.

| File | Signals | Tests | Base checks and replacement behavior |
| --- | ---: | ---: | --- |
| `accepted_artifact_red_phase.rs` | 20 → 0 | 29 | Artifact fields, policy flags, accepted sequence and persisted encoding now use fallible comparisons. Warning gate 15 remains valid and 16 invalid. The digest, proof and journal round-trip cases remain separate. |
| `gate_bound_decision_fjall.rs` | 3 → 0 | 1 | The bound decision test still checks kind 55 and compares the complete ordered event slice across Fjall reopen. A mismatch propagates an error. |
| `gate_bound_wire.rs` | 12 → 0 | 6 | The ID, frozen byte and round-trip comparisons now call the shared helper. Legacy decision and opened tags 44 and 48 remain fixed alongside bound tags 54 and 55. |
| `gate_opened_full_record.rs` | 14 → 0 | 4 | The old tag, run, sequence and payload checks now compare kind 48, run 100, sequence 42, gate, timestamp and requester. Reopen, wrong-run rejection and lifecycle neutrality remain covered. |
| `manual_qa_smoke.rs` | 6 → 0 | 4 | The successful trim still deletes three and leaves two. The second trim must report `NoOp` and zero deletions. Explicit error matching preserves the no-snapshot and retention-policy checks. |
| `policy_decision_full_record.rs` | 38 → 0 | 15 | The old policy envelope and event comparisons now propagate errors across decision variants, ordered events, taints and reopen. Invalid payloads, run mismatch, sequence identity and the tag 10 fixture remain tested. |
| `policy_pin_legacy_layout.rs` | 3 → 0 | 2 | Three explicit inequality branches reject any change in historical bytes, envelope kind or decoded event for tags 24 and 36. These replace the three equality macros in the shared layout check. |
| `policy_pin_wire_contract.rs` | 14 → 0 | 6 | The helper compares stable IDs, envelope and event kind agreement and round trips for unverified tags 24 and 36 and pinned tags 39 and 41. |
| `recovered_blob_trim.rs` | 4 → 1 | 1 | Four inline checks now call `check_blob`, which compares borrowed optional records by value. `check_missing` still matches the exact missing digest. The loop checks the trimmed and never-inserted digests and verifies every other payload survives. |

## CLI and workspace findings

| Path | Signals | Tests | Base checks and replacement behavior |
| --- | ---: | ---: | --- |
| `crates/velvet_ballistics/tests/cli/f5_example_input_shape.rs` | 3 → 0 | 4 | The previous rejection helper expected the same four-field report for every error. It now requires exit 2, empty stdout and equality of the entire parsed stderr object. Malformed shapes additionally require the complete `TYPE_MISMATCH` diagnostic at `$.examples`, including the span at line 11, column 3 and repair. Wrong results retain the four-field expectation. Quick, standard and full profiles run both cases. |
| `crates/workspace_tests/tests/runtime_strict_resume_crash_prefix.rs` | 21 → 0 | 4 | The two original durable completion cuts still check recovery without reissuing an action. Local fallible comparisons check the journal prefix, unchanged optional input receipt and terminal attempt, value and taint. Two additional tests exercise scripted refusals and compare seeded replay with uninterrupted execution. The schedules are bounded. |
| `crates/workspace_tests/tests/vb_hxm0_acceptance_catalog.rs` | 2 → 0 | 13 | The old check required a readable tracker plan, searched for the first PO-007 line and checked its evidence path. The new check compares the catalog target and parses `crates/workspace_tests/tests/fixtures/acceptance-traceability.json` for PO-007, BDD-KYYF-007 and the expected evidence path. If the tracker exists, one trimmed plan line must equal the complete fixture. |

## Open review decisions

The catalog changes the missing-file contract. A source archive can now pass with the checked-in fixture alone. In this checkout the fixture matched one line of `.beads/vb-kyyf/proof-obligations.planned.jsonl`. That check does not detect a missing tracker or exclude another conflicting PO-007 line. Decide whether release CI must separately require the original tracker and a unique obligation. The fixture does not demonstrate that the referenced evidence was produced.

The CLI expectation now encodes a specific diagnostic location. Check the source fixture and diagnostic contract together before accepting future changes to that location. The seeded replay results cover the exercised histories and do not establish unrestricted model equivalence.

Before recording any justification, review the exact current diff, rerun the relevant targets and identify an applicable tracked issue for each finding. Bind any accepted replacement to its actual file and helper or fixture blobs, including the relocated workspace test. The scanner and `scripts/test-integrity-justifications.tsv` are unchanged by this proposal.
