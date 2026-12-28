# Step, lane and loop decisions (C)

`step-lane-loop.tsv` reconciles all 253 input rows by file and function against
`c2113cecf` plus this branch. 140 are bound callers (including prior kernels),
37 have property oracles (35 arithmetic/wire rows plus two ID conversions),
10 are adapters, 51 add no separate rule and 15 have identified callers.
A binding names the proof and freezes the Rust call site, **not** a proof of
its surrounding I/O, library operations, graph construction or error mapping.
In particular, signal conversion is lossy. It is not claimed to round-trip.

| Production obligations | Sequence property | Example planted errors |
| --- | --- | --- |
| 081, 250, 251, 269 | Page progress, identity, bounded iterator suffix, empty transport suffix | stale witness, skipped cursor, ignored lineage |
| 252–254, 263, 268 | Lane progress, nested completion, distinct evidence, greatest eligible owner, nested start scan | extra batch, foreign backedge, duplicate slot |
| 255–259, 265–267 | Action and checkpoint bounds, dispatch prefix, invocation identity, names, taint and finite values | bypassed capacity, wrong key, nonfinite value |
| 260–262, 264 | Together accumulation, stack access, first choice and signal/retry routing | wrong branch, stack overflow, uncontracted action |

Verification uses `scripts/check-verus-production-binding.sh` and the planted
changes registered in `scripts/check-queue-verus-mutants.sh`. For C, run each
body mutant through Verus with `--no-cheating` and require a postcondition
failure. For each changed call require the named `dst-verus callers` mismatch.
The byte tests compare against wider arithmetic, explicit encodings, independent
state oracles or canonical re-encoding. Fuzz entry points: `checkpoint_value_cursor`,
`collect_hydrate_events`, `vb_rpch_slot_extra_collect_fuzz`.
