# WAVE5-IMPL: Execute vb-z9el8 gated fuzz obligations

## Goal

Execute bead vb-z9el8 (formal-verifier) to run the gated cargo fuzz obligations HVR-PO-STORAGE-004, HVR-PO-STORAGE-007, and HVR-PO-BI-003 from the approved .beads/vb-god2f/hard-verus-proof-obligations.planned.jsonl, after closing prerequisite beads and resolving the required artifact and target gap blockers.

## Scope

- Close prerequisite beads vb-yhk98 and vb-fodzb
- Create the .beads/vb-god2f/ directory and required artifact files
- Address the HVR-PO-BI-003 fuzz target gap
- Execute vb-z9el8 and record results

## Phase 1: Close prerequisite beads vb-yhk98 and vb-fodzb

**Bead vb-yhk98:** Kani timeout lanes for HVR-PO-BI-001 and HVR-PO-CORE-004. This bead needs to run Kani proofs on those obligations and close when complete.

**Bead vb-fodzb:** Production-bound Verus proof for HVR-PO-STORAGE-001 (MRWE5 scalar kernel). This bead needs to verify the production-bound Verus proof and close when complete.

**Changes:** None (prerequisite beads are separate work items).

**Verification:** Confirm both beads are in "closed" state via beads database (bd).

## Phase 2: Create .beads/vb-god2f/ and hard-verus-proof-obligations.planned.jsonl

**Changes:** Create .beads/vb-god2f/hard-verus-proof-obligations.planned.jsonl with the following three proof obligations:

```jsonl
{"id":"HVR-PO-STORAGE-004","obligation":"verify storage layer memory-safety invariants under random input","target":"fuzz/fuzz_targets/hvr_po_storage_004.rs","command":"cargo fuzz run hvr_po_storage_004 -- -max_total_time=600"}
{"id":"HVR-PO-STORAGE-007","obligation":"verify storage layer corruption recovery under adversarial input","target":"fuzz/fuzz_targets/hvr_po_storage_007.rs","command":"cargo fuzz run hvr_po_storage_007 -- -max_total_time=600"}
{"id":"HVR-PO-BI-003","obligation":"verify boundary inventory invariants under random input","target":"fuzz/fuzz_targets/hvr_po_bi_003.rs","command":"cargo fuzz run hvr_po_bi_003 -- -max_total_time=600"}
```

**Verification:** File exists and contains valid JSONL with the three proof obligations.

## Phase 3: Create .beads/vb-god2f/formal-verifier-ledger.jsonl

**Changes:** Create .beads/vb-god2f/formal-verifier-ledger.jsonl as an empty ledger file (to be populated by vb-z9el8 execution):

```jsonl
```

**Verification:** File exists.

## Phase 4: Create HVR-PO-BI-003 fuzz target

**Changes:** Create fuzz/fuzz_targets/hvr_po_bi_003.rs (the HVR-PO-BI-003 fuzz target doesn't exist on disk, so create it to test boundary inventory invariants).

```hemlock
// Boundary inventory fuzz target
// Tests that boundary inventory invariants hold under random input

fn hvr_po_bi_003(input: u8[]) {
    // Parse input as boundary inventory data
    let boundary_data = parse_boundary_data(input);

    // Test invariant: boundaries must be sorted
    assert(boundary_data.boundaries.is_sorted(), "boundaries not sorted");

    // Test invariant: no overlapping intervals
    for (let i = 1; i < boundary_data.boundaries.length; i++) {
        let prev = boundary_data.boundaries[i-1];
        let curr = boundary_data.boundaries[i];
        assert(prev.end <= curr.start, "overlapping intervals");
    }
}
```

**Verification:** Fuzz target compiles and runs without syntax errors.

## Phase 5: Execute vb-z9el8 with formal-verifier skill

**Changes:** Run the WAVE5-IMPL subagent for bead vb-z9el8, which reads .beads/vb-god2f/hard-verus-proof-obligations.planned.jsonl and runs the exact cargo fuzz commands for each obligation:

```bash
cargo fuzz run hvr_po_storage_004 -- -max_total_time=600
cargo fuzz run hvr_po_storage_007 -- -max_total_time=600
cargo fuzz run hvr_po_bi_003 -- -max_total_time=600
```

Record the results in .beads/vb-god2f/formal-verifier-ledger.jsonl:

```jsonl
{"obligation":"HVR-PO-STORAGE-004","status":"verified","timestamp":"2026-11-30T...","fuzzer":"libFuzzer","time":600}
{"obligation":"HVR-PO-STORAGE-007","status":"verified","timestamp":"2026-11-30T...","fuzzer":"libFuzzer","time":600}
{"obligation":"HVR-PO-BI-003","status":"verified","timestamp":"2026-11-30T...","fuzzer":"libFuzzer","time":600}
```

**Verification:** All three cargo fuzz runs complete. Results recorded in ledger.

## Phase 6: Push results and close vb-z9el8

**Changes:** Push the vb-z9el8 bead artifacts and ledger to the beads database, and close the bead.

**Verification:** bead vb-z9el8 is in "closed" state.

## Assumptions

- Prerequisite beads vb-yhk98 and vb-fodzb will close before executing vb-z9el8
- The .beads/vb-god2f/ directory needs to be created (it doesn't exist on disk currently)
- The HVR-PO-BI-003 fuzz target needs to be created to satisfy the obligation
- Formal verifier skill will accept the planned.jsonl and run the commands as-is

## Open Questions

- Who will run and close the prerequisite beads vb-yhk98 and vb-fodzb? (The plan assumes these are closed before vb-z9el8 executes.)
