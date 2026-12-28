# TLA group 08: admission, quota and budgets

**91 assigned rows.** 38 bound (4 new-action rows, 12 binds, 19 component steps and 3 public configuration setters exercised by tests). The runtime setters configure aggregate capacity and resource quotas, the latter forwarded to the shard setter. Seven exact Rust replays hit all 38 functions under LLVM coverage at `ec252f189`. `census.tsv` gives the per-function decisions and `census_executed.tsv` the execution bindings. Only these claims were remeasured, not the full repository. The regenerated census has 388 covered, 854 uncovered (354 unmeasured), 552 excluded.

36 exclusions: 32 local static budget calculations, a usage read, configuration secret-name collection, a local artifact digest and a historical borrow. 17 left open: 15 reserved for Claude to measure and two protected continuation-carrier steps (`component_allowance`, `ComponentAllowance::drop`). No production change, bug or model disagreement found.

## Finite checks

`bash scripts/check-runtime-models.sh --update-fixture` then the normal gate, using the jar alongside `tlc`. Counts below are generated / distinct / depth / exported edges. Deadlock checks enabled, terminal stuttering, no liveness claim.

- AdmissionStock **72/48/2/24**: two slots, reuse, exhaustion and shape refusal, checkout membership with a peer and duplicate submission counts. Stock, ownership and count checks rejected four mutants.
- AdmissionCleanup **24/20/5/16**: normalized positive tenant cost, refusal, completion versus four-row journal exhaustion, state release and shutdown. Capacity, single charge, return and cursor custody rejected four mutants.
- FinishBudget **9/6/2/3**: one byte short, exact and one spare against the real encoded finish row with prior usage. Fit and publication rejected two mutants.

## Production probes

All **39** isolated edits caused failing replay assertions, not build failures. Restored controls passed. The two tenant probes linked the production ledger modules directly with their existing quota replay. The others used runtime or storage test binaries. These are bounded examples, not a proof of Rust equivalence.

- Pool and queue: omit consumption, credit, reset on reuse, give-back, check-in or removal of the final submission index.
- Quotas: ignore capacity or limit updates, bypass reservation/release, disable the owner guard, skip state or shutdown cleanup, insert zero tenant usage or retain a zero entry.
- Admission: omit aggregate reservation, cost handoff, rollback, release amount, individual tail or header append. Misroute each of seven submission wrappers and direct admission, or acknowledge a duplicate.
- Storage: invert existence refusal, skip the acceptance stage, omit header, owned inputs or compatibility data. Finish: bypass the byte guard or suppress publication.
