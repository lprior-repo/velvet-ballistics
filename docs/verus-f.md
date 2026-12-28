# Compiled workflow checks (F)

[Inventory](verus-f-rows.tsv) uses paths under `crates/vb_core/src/`. Of 214 declarations,
84 use or delegate to a checked guard, 33 are components of larger decisions,
72 are adapters, 23 have differential tests and two have callers despite being
listed as unused. Numbers refer to `PO-VERUS-*`, not declaration counts.
Component descriptions give context, not additional proof claims.

| Obligations | What the production guards establish across calls | Example rejected change |
|---|---|---|
| 211–215 | Forward paths grow, regions nest strictly, caps compose, arena partitions respect boundaries and sibling order does not affect the lane end. | Accept a self-edge, reverse the blob bound or ignore a sibling. |
| 216–220 | Input intervals, merged reads, lifecycle permissions, peak accounting and repeat/loop edges preserve their constraints. | Read an absent fact, retry after completion or allow an escaping backedge. |
| 221–225 | Concurrent classification, symbol order, successor bounds, DFS colour actions and owner/entry identity. | Miss a start, allow duplicate aliases, descend into an active child or seed a foreign frame. |
| 226–229 | Default and keyword applicability, secret roots and cursor aliases, start/join links and exact stack peaks. | Permit missing runtime secrets, lose a move source, ignore a join ID or pad the peak. |

Verus verifies the kernels, not the complete graph walk, conversions from every
node variant, allocation, sorting, or the slot-flow fixed point. Caller snapshots
check wiring, not semantic equivalence. The wire oracle compares primitive
Postcard schemas including errors and remaining bytes. The other properties use
independent coordinates, arities and counts. No production bug was identified.

On the final guard sources: 19 direct Verus checks, 54 rejected kernel changes
(Verus JSON failure check), 20 rejected caller changes (19 pin sets), and 23
rejected property mutations. The full upstream Flux run checked 143 functions,
none trusted or ignored, with 63 rejected changes. Runtime models, drift,
formatting, product clippy with warnings denied, 3,057 core unit tests and the
wire integration test passed. Both shipping suites passed (37 tests, including
two new checks that each rejected a planted bug). The instrumented wire harness
completed 100,000 coverage-guided iterations. Verus mutations were scoped to F;
the unrelated queue mutation suite was not run in full.
