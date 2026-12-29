# VB-056: runtime and storage replay comparisons

Scope: e1c2ebb62 to aeb429ec9, plus the native queue import in f82a19462.
These findings concern specific blobs, not permission to omit a test. The
replacement macros borrow both operands, return errors to the caller, and
have positive and first-failure controls. The following differences require
more than a macro name comparison.

## Compiler and runtime

- Finish boundaries still check seed slot resolution, constant and node identity,
  absence of extra inputs and maximum slot count. Numeric operands use fallible
  equality and distinctness helpers, including the exact action IDs, slots,
  continuation, and list contents.
- Frame-pool reacquisition errors now fail directly rather than asserting false.
  Command fixtures require the same finish ID and slot zero. The membership
  probes propagate insertion errors and require None on the first insertion;
  they still test that the other run retains its entries.
- Dispatch cuts reject the wrong ticket owner, step, action, prior attempt,
  stale fence, or mismatched pending snapshot. Action boundaries reject
  any foreign run. Duplicate cancel/kill capture is an error. Resume requires
  exactly the single expected trace entry and correct gate owner. Both live
  gate maps still compare by value to the entire reconstructed maps.
- Iterator reentry still executes the checks under Kani: in a non-test Kani
  build the aliases are core assertions, with the concrete engine error type.
  The cfg(test) arm propagates errors to libtest. The native queue module
  contains only a Rust test with a dev dependency. Its cfg(test) guard keeps
  that test in libtest without making proptest a Kani library dependency.
  No Kani proof declaration is conditional on that new guard.
- VB-246 reserves a run ID for a durable prefix. The old sequence-zero fixture
  failed before the intended compatibility check. Both paths now use real
  admission, install the replay-only decision before first drive, and require
  five rows and refusal in Initial. A separate test requires RunAlreadyExists,
  unchanged journal and no in-memory state for the original duplicate case.
  These six focused tests passed. The timer model separately confirmed the
  warm and reopened duplicate refusal across 128 seeds and 2,410 operations.
- The recovery recording parser consumes successive complete two-byte hex
  pairs, the same floor(length / 2) pairs as before. No recorded answer
  was replaced. The stored comparison calls the renamed replay_all_rows on
  the same prefix. Dropped and pending trace fixtures propagate an invalid
  owner/position before comparing complete ordered event vectors; every
  required push must succeed.

## Storage

- Encoder length uses checked header plus payload. Truncated headers and
  kind-mismatch prefixes use checked slicing and still must fail decoding.
  Projection requires the exact lifecycle label. Refusal checks still examine
  each prefix and require the same recovery error.
- Admission checks compare drained and written counts, conserve queue depth,
  require exact retained inputs, ordered rows and other-run identity, and
  retain 123 and 1,496 paths. Submission still requires the exact acceptance,
  origin, policy, budget, digest, empty granted set and live decision.
  The atomic admission test still requires no pending staged event. All six
  consumers use the same TLC loader rather than compiling six copies.
- Recovery replay expands both keys and all four event kinds from the empty
  word through length four. This is 1 + 8 + 64 + 512 + 4096 = 4,681 words.
  It compares each prefix beginning with the empty prefix, checks decision
  count and state, sorts and compares full rows to the unchanged fixture.
  Key slots remain (0,1) and (1,2). Frame hydration requires exactly 31
  columns, typed token shapes, exact seed fields or placeholders, summary,
  refusal class and tail fields. The focused run rejected 53 malformed inputs.
- Trim still rejects destructive operation, preserves events and compares both
  no-op results with zero deletions. Timer envelopes check exact encoded length,
  byte retention, reserved sequence rejection and oversize refusal. Error
  classes have an explicit equal-length precondition before all ordered pairs
  are compared; the journal variant and its fault must match together.
- Startup still generates steps from 2 to 2 + steps exclusive and fails on
  overflow. It rejects a zero run index rather than wrapping. It checks both
  retry discovery bounds, the complete retry fixture, all six expiration rows
  and the persisted contents. All three startup tests passed, including 242
  model rows. These are scoped checks, not a coverage ledger.
