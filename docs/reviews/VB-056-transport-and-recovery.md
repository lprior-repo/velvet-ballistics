# VB-056: transport, recovery and verification checks

Scope: the flagged test blobs from e1c2ebb62 through 89f08be5d. The test
integrity checker binds each finding to its original and replacement sources.
The following are reasons for the specific substitutions, not exceptions for
future assertions. An error returned by the test, including a missing field or
failed conversion, must fail the test. None of the checks below is a discarded
Result or a proptest input rejection.

## Replay domains

- FrameSlots builds the expected cell vector from the fixture, checks for
  missing and extra entries and compares the full borrowed replay view, PC,
  executed count and step count. The before/after equality bit is still checked.
  A truncated view was detected by the replacement test.
- Query frame properties compare the same tag, alias and truncation outcomes.
  The same prefix cuts are taken with get, and the first byte is still
  corrupted to 0x7f. Missing data fails instead of panicking.
- The prior IPC-runtime-boundaries and replay-comparisons reviews describe the
  retry suffix scan and RecoveryReplay input changes. All 70 retry histories
  and 4,681 recovery rows remain. The added post-retry image check compares
  recovery from an earlier image plus tail against full recovery; stale attempt
  authority must be refused. Owned summaries and pending keys are additionally
  checked for accepted recovery prefixes. This does not extend the model to
  workflow or terminal rows that it does not contain.
- ServeTurn keeps first, last and no duplicate (indices 0 and 64 for the
  duplicate cases). Every row runs once through turn and again through the
  wrapper. Both check committed events and pending writes. On a wrapped
  duplicate, one drain must account for the recorded residual commands and
  leave zero depth. Otherwise no drain is allowed and expected depth remains.
- Authority sequence numbers still use prefix length plus index. Launch still
  compares the fault case with the one-based step and the oversized count;
  checked addition and exact conversion fail on overflow.
- Checkpoint stats fail directly for duplicate drains, invalid or duplicate
  prefixes, incorrect outcomes or a count other than 465. Reporter comparisons
  return errors on mismatched messages, order, totals, channel close, or
  shutdown timing. Grace remains at least 250 ms and strictly below 2 s.

## CLI contracts

- The semantic diff and event renderer use one typed catalog instead of
  compiling the fixture twice. Both still check the event type, actual
  sequence, event name and rendered fields. The step-helper tests inline the
  validation-failure exit code and keep the exact slot value and empty cases.
- Agent context, argument emit, incident-in-flight, journal diff, lifecycle and
  CLI parts D/E check named JSON fields with get, pointer or typed accessors.
  Missing expected fields now fail explicitly. This preserves the positional
  and flag contracts, exit status and diagnostic message, failure code, side
  effects, hints, run identity, step, event type, total, empty page and
  missing-run checks. All 24 lifecycle cases are still required, including
  the exact persisted records and reopened states.
- Run-step setup propagates tempdir errors rather than forcing a failed
  assertion before an error return. Strict and journaled refusals still check
  non-success and their expected diagnostics. A wrong expected exit code was
  rejected.

## Workspace checks

- The census and transition-ID controls still require exact assignment or the
  intended rejection, including omissions, drift, unknown models, stale
  bindings, unreachable actions and missing executable evidence. Test helpers
  turn unexpected success into an error instead of expect_err. Dispatch groups,
  delegated retry tails and conditional enums must reject changed routes or
  payloads, missing arms and rebinding. Mutation setup itself must succeed.
  Runner audit still rejects missing, ignored and substituted selectors.
- Quality checks keep the exact empty-scan status and zero files; the saved
  measurement must match before the altered commit is rejected. Replay still
  compares the full failure signature, log bytes and JSON output tail.
- Durable ingress uses recover_turn = cut + 1. Requiring length greater than
  recover_turn is equivalent to length at least cut + 2. The same indexed
  recovery and one-based millisecond timestamps are required. Overflow fails.
- Parallel lane bounds still require one plus the width capped at four; the
  same start and completion events increment the counters. Handled foreach
  still divides ten by each nonzero input. Invalid divisors now fail explicitly.
- Redrive retains the inclusive cut range from start + 1 through the final row,
  exact next attempt and journal sequence, altered sequence damage, ticket
  identity, fence increase, receipt validity and unchanged recovery state.
  Handler cuts check the first two tickets and start plus offset. Fence parity
  still requires the next attempt, and arena recovery borrows a one-element
  slice instead of cloning its one member.
- Parsed validation fails on an invalid source or a record count other than
  one. Owner, threat, approval status and local source path must match exactly.
