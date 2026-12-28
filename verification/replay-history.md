# Group 07: replay history

`ReplayHistory` complements `ReplayOrder` (admissible walks). It explores 19 bounded histories, 129 generated and 110 distinct states. Its 91 non-stutter edges drive `replay::tests::history::history_replays_tlc_edges`. Each step uses the production PC, not the fixture PC. The comparison includes the action, PC, charge, six slots with taint and resolved aggregate contents, collector cursor, flight and step marks. The fixture is a set keyed by program and ordinal, consumed exactly once. No production changes or disagreement found.

| History | Contract |
| --- | --- |
| True, False, Missing, Retry | Scalar and aggregate writes precede continuation. Test both branch directions, missing-copy refusal and exhausted retry. |
| Pages, Empty, Each, Reduce, Repeat | Track page ownership and source restoration, iterator tokens and item labels, reduction and high/low repeat state. Check both individual steps and folded collect boundaries. |
| Together, First, All, Fan, Lane | Reserve and release flight, return only the first success or ordered lane values, and charge lane bodies rather than join jumps. |
| Trace, Denied | The journal caller supplies success marks. Only a succeeded owner authorizes resetting a completed body. Compare before and after rearm. |
| Boundary, Failure, Wrong | Replay reads but never appends journal entries. Stop before target suspensions, consume only earlier Do/Ask/Wait receipts, execute deterministic targets. A valid failure abandons the open group without charging Do. An incorrect handler changes nothing. |

The plans isolate replay, not compiler validation. Scalar and legacy cases use test-built IR, including deliberately missing input. Dynamic lanes use checked concurrent requirements. This is not arbitrary-plan or crash-recovery coverage.

**Rows.** Of 65 rows, 60 have individual replay bindings: 42 new, one rearm binding, 15 helpers, and two retained public wrappers. `replay_frame_up_to` has no current product caller and is exercised at a before-target cut. `replay_step` is used by replay and runtime taint tests, here by Retry. `replay_node` delegates and `eval_expr_for_replay` returns a value and label without changing the frame. Both are excluded with the calling transitions checked. The three `step/route.rs` measurements remain reserved for Claude.

**Negative controls.** Each of 12 model invariants rejected its named gate edit. [Row evidence](replay-history.tsv) records the 62 concrete Rust edits and first failures. In a temporary vb_core source copy, each function selected its edited body only for its own run. The unchanged exact replay failed 62/62 (exit 101), with passing unmutated runs before and after. No switches ship.
