# VB-056: IPC replay and schedule observation

Compared the test changes in 09aec1d8b with 47bec69a2. The integrity checker
reported two changed expectations and one new conditional helper. This review
covers those three differences only, not the other CI gates.

## IPC header and dispatch

Both fixtures in crates/vb_ipc/tests/fixtures were compared as sets of complete
lines, not just command names. For each fixture, both the old and new line counts
match their unique counts, and the old set is a strict subset of the new one.

| Fixture | Retained | Added | New total |
| --- | ---: | ---: | ---: |
| ipc_header.txt | 171 | 27 | 198 |
| ipc_dispatch.txt | 66 | 12 | 78 |

ListSetAside, CommandOutcome and ListEventsWithStats each contribute nine header
cases and four dispatch cases. No old response, error precedence or state
expectation changed. The header test still checks unique (tag, faults, flags)
triples; the dispatch test checks unique (command, scenario, path) triples, the
response and post-request state. Replacing the two old cardinalities is required
to replay the larger TLC domains, not an allowance to skip a row. The header and
dispatch replays passed, as did the shipping dispatch binding. A duplicate row
still fails even if the total number of rows stays constant.

## Journal observation

In crates/vb_runtime/src/shard/impl_parts/chunk_001/journal_append.rs the
observation moved out of append_journal_event_batch into the free function
observe_schedule_offer. The caller is already excluded under Kani, the call is
test-only, and the thread-local destination already requires test and not Kani.
The helper uses that same effective condition. No test or production append is
newly conditional. The closure reads the pending ticket and queue depth only
when the last event is an ActionScheduledTicket, after sequence reservation but
before the journal attempt, just as before extraction.

The unchanged journal_before_dispatch_replays_commit_cuts test passed. It checks
attempts 1 through 3, covering Ack, LostAck, Orphan and Refuse except for the
inapplicable first-attempt Orphan, and compares the full ordered observations
with dispatch_cuts.txt. This is a native runtime observation, not a Kani proof.
