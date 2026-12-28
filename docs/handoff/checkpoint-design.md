# CP: checkpoints of a run. Design, not built

**In one paragraph.** The journal stays the only truth and does not change. Between two turns the server replays a long run's durable rows a slice at a
time, with the same code a restart uses, and at a pause stores the state of that replay beside the journal. A restart takes the newest stored state that fits the
journal and replays only the rows behind it. If anything about it is wrong, the restart replays everything, as today.

## Decision that shapes the rest: store the replay, not the live engine
"Same as a full replay" can be reached in two ways: photograph the live run and show that a replay would give the same, or store the replay itself, half way.
I recommend the second.
- Rows behind a checkpoint must be replayed in either case, and only the replay driver can do that (`Driver`, vb_storage recovery/complete_scalar/driver.rs:14). It must
  start from a stored state, so its state is what has to be stored. A live run does not hold it.
- With it, sameness is a property of one fold: fold(rows) = continue(store(fold(first rows)), other rows). That can be tested at every pair of cuts without a server.
- The shard does nothing: no copy of the run inside a tick. The price is that each row of a long run is replayed once more.

## Which mechanism to build on
| Today | Verdict |
|---|---|
| `run_continuation` + `continuation_carrier`, row kind 43 | Delete the code, keep number 43 reserved and refused. It accepts one situation only, a collect that just ended before Finish, and no wait, question, action or retry. It sets the journal bytes to 0. A row of kind 43 makes a run unreadable, also for today's server. |
| `RunSnapshot`, keyspace `run_snapshot` (snapshots.rs, hydrate, tail_kernel) | Delete later. Slots and taint only: no program counter, step states, values or counters. Its readers do the opposite of what is wanted: a damaged or too new one is an error (journal/replay.rs:34-48, 77), and `events_for_run` skips the rows before it. Nothing in production writes one, but `write_snapshot` is public. |
| `RunCheckpointV1` in retry rows | Keep, it is stored in journals. Its three parts (frame, values, collect) are sound: see the measurement in CP.md. |
| The replay driver | **Build on this.** |

## Where
A new keyspace `run_checkpoint`, key run + sequence number, own magic number. Not a journal row, because a row would
(1) be refused by every binary that exists, so the run could not be recovered; (2) move the sequence numbers, and timer generations are made from them, so a run with
checkpoints would no longer equal one without; (3) use up the run's journal bytes, 65,536 rows and 64 MiB.
Content: format version, replay rules version, run, last covered row S, digest over the stored bytes of rows 0..S, artifact and workflow digest, the image, a digest over all of it.
The image: driver state (frame, values, open step, ticket with ABI digest, wait, question, retry fence, attempts, admission flags) and every other fold over the rows:
summary counts, collect state with page history, gates with used receipts, issued tickets, highest token, action attempts, journal bytes, tenant, origin, open schedule and deadline.
Not in it: workflow and contracts (the artifact has them), secrets (only their names, as in the journal), quota (charged again at start).

## When
- After a flush, if a run has `checkpoint_every_rows` (default 4,096) synced rows behind its last image. One run at a time, at most 256 rows a turn. A crash only loses this work.
- The image is stored at the last pause within the synced rows: nothing half done in the replay, so the run is between two steps or waits for something. An open wait, retry, question, action, page or lane is fine.
- Only synced rows are covered. The image itself needs no sync: a lost one costs time, not data. The two newest are kept, and none once the run is over.
- Over `checkpoint_max_bytes` (default 1 MiB): not stored, counted, tried again after the next interval. Values are never freed inside a run, so images grow with the run.
- Runs whose history the driver does not follow alone (old row kinds) get no image.

## Start
The startup scan reads every row anyway to judge the run. It then also computes the digest. Newest image first; the first that passes all checks is used, otherwise the older one,
otherwise a full replay. An image is ignored if: missing; unreadable, torn, wrong digest; another format or rules version; another run, artifact or workflow; S beyond the last row;
digest of the rows differs (the journal was put back from an older copy and went on differently); it does not stand at a pause; it breaks a size or structure check; **or the rows behind it do not
replay from it**. No such error leaves this function: the full replay alone decides whether a run can be recovered. Each reason has a counter and one line in the log.
The rules version must rise when replay code changes; a test that hashes those files, like `REVIEWED_SOURCE`, enforces it.

## Bounds, switches, compatibility
| | |
|---|---|
| Shard per tick | a comparison of two numbers |
| Server per turn | 256 rows replayed, or one write of at most 1 MiB. **Time not measured yet; step 5 measures it and sets the numbers** |
| Disk | 2 x 1 MiB per live run, not charged to the run |
| Restart | about 4,096 rows replayed per run. All rows are still read once |
| Off | `checkpoint_every_rows = 0`: nothing written, nothing read. Deleting the whole keyspace is always safe |
| Shadow | `checkpoint_mode = shadow`: write, and at start do both, compare, report, use the full replay |
| Older binary | opens the store and ignores the keyspace (fjall loads unknown ones; to be shown by a test). Back on the new binary the images still fit, because the journal only grows |
| Newer format | ignored by version, full replay |

## What the model says
specs/tla/RunCheckpoint: rows, sync, image begun and stored while the run writes on, crash in between (old, new or torn image), rot, an older journal put back, start.
Promises SameAsFullReplay, NeverNewerThanTheJournal, DamageFallsBack; the run ends; a start has a bounded tail. 494,565 states generated, 129,902 distinct, no error. Ten planted bugs, all reported.
It taught one rule: "not newer than the journal" is not enough. After an older journal is put back and grows again, an image can have a good number and the wrong past. Hence the digest over the rows.

## Decisions for the owner
1. **Store the replay instead of the live engine?** Recommended: yes. Cost: rows of long runs are replayed twice.
2. **On by default?** Recommended: `shadow` in the first release, `on` in the next if no difference was reported.
3. **May a start skip reading the covered rows?** Recommended: not yet. Reading them finds damage as today and keeps "same as a full replay" true for a damaged journal too. The gain is then only
   the replay, not the reading, and the limits of 65,536 rows and 64 MiB per run stay. Skipping would later be needed to lift them.
4. **Images outside the run's byte budget?** Recommended: yes, with their own limit. Charged, a run could fail because the server saved it.
5. **Delete `run_continuation`, `continuation_carrier` (about 2,000 lines, and 3,700 lines of tests) and later `RunSnapshot`?** Recommended: yes, once step 6 has landed.
