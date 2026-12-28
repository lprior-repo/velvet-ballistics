## E. Build plan. Each step lands alone; production changes behaviour first in step 7
1. **Driver without lookahead.** An open retry is a state of the driver. Proof: Verus on the decision; all recovery tests; `timer|replay alone` leaves GAPS.
2. **Every reader of all rows becomes a fold**, one commit per reader, `RecoveryFold { push(row), paused(), finish() }`. Test: old function against fold on every prefix of every fixture; the old one goes when they agree.
3. **Image format.** `store(fold)`, `load(bytes)`, version, rules version, size check, golden bytes, fuzz target. Test: for all plans and all cuts S < T, continue(load(store(fold(0..S))), S..T) equals fold(0..T), whole recovery command. This is the promise of the owner. Add gates, operator retry, together, secrets.
4. **Keyspace `run_checkpoint`.** Two newest, delete at end of run. Tests: torn writes at every crash cut (crash_dst), a binary that does not know the keyspace.
5. **The worker** in the turn of the server, off by default. Kernel `due(rows, last, every, paused)` with Verus. Measure time per turn and per restart; set the defaults from that.
6. **Choosing at start.** Kernel `fits(...)` with Verus; digest in the startup scan; fallback on every error; shadow mode. Now the model prints its paths, a replay drives the real server through them, and it is registered with the ten planted bugs.
7. **Shadow on**, in the simulator first: crashes, rot, an older journal put back, all kinds of pause. Then on.
8. **Delete** `run_continuation`, `continuation_carrier`, then `RunSnapshot` and what reads it (append baseline, tail kernel, hydrate, trimming, ai-context). Kind 43 and the old keyspace name stay reserved.

