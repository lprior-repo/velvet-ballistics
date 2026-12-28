# Group 17: inspection, evidence and snapshot publication

Of 28 listed functions, 14 have individual measured bindings and 11 have
individual exclusions. Three assigned to Claude remain unchanged: tick row
limit and the two dropped-command counters. No production change or mismatch.

`bash scripts/check-runtime-models.sh` pins each cfg, checks all generated and
distinct states, and compares the sorted fixtures. Focused runs of its TLC
commands (`-workers 1 -seed 0 -fp 0`) and controls gave:

| Model | Generated / distinct / depth | Replay edges | Model defects detected |
| --- | --- | ---: | --- |
| InspectMailbox | 28 / 9 / 3 | 9 | stale reply, double take |
| EvidenceBuffer | 1117 / 186 / 4 | 186 | prepend, clear on refusal, retain after drain |
| SlotEmission | 17 / 9 / 2 | 8 | duplicate output, lost gap |
| JournalSnapshot | 160 / 38 / 4 | 37 | missed sync publication, erase other key, damage on refusal |

These are finite safety checks with deadlock checking, no fairness or liveness
claim. One shard and two correlations exercise replacement and consumption.
Five event kinds and two places refine the aggregate tick budget before journal
preparation. The drive routes include absent and aliased slots. After flushing
two events, the storage replay exercises both snapshot keys, including older
and replacement writes, and one oversized refusal. It drops the journal, cuts
at the recorded sync boundary and checks both rows and full history on reopen.
`put_snapshot` does not enforce increasing sequence numbers. This is not a
proof of kernel persistence, concurrent I/O or failure during SyncAll.

All four replays passed. The repository LLVM measurement loop and census AWK
mapper confirmed 14/14 selected claims at `ba15ccf44` (other ledger entries
retained, not remeasured). In a `git archive` of `dbcf23b33`, each baseline
passed, then each of 14 faults enabled separately failed its own replay:

- Skip `handle_inspect`, return None from the shard take or the runtime take.
- Suppress each of five collector pushes separately, or clone instead of drain.
- Skip collect or error evidence, disable deduplication, or omit the gap report.
- Return success without committing the snapshot batch.

Exclusions cover six local journal/trace builders, a trace accessor, a local
ask vector and three observer drains. Public `TraceRing::drain` remains for
trace tests and `kani_trace_ring`. Full gate results are reported separately.
