# Storage decisions E: partial results

Row numbers are physical lines of `slice-4-decisions.tsv` (header = 1). Synced with `814739136`.
No production defect found. Covered 31/95 decision rows and 16/121 byte rows.
The proof counts below are Verus checks, not row counts. Each proof imports production code.
Pins constrain the actual Rust calls and error mapping, not the correctness of hashing, codecs or I/O.

| Rows | Evidence | Negative controls |
|---|---|---|
| 1068 | 200 submission_identity (3): recorded, evidence and input identities agree across reissuance | stale evidence, skipped input comparison |
| 1073 | 201 submission_origin (3): first eligible clock sample even after rollback | reject equality, substitute current time |
| 1049,1058 | 202 admission_binding (3): pinned scalar and owned records match the same admission | cross-run match, ignore each digest |
| 1010–11 | 203 schema_transition (5): live chains stop at first major change | replay overrides migration, replay live, hide major change, relabel replay |
| 1085–86 | 204 batch_shape (6): no inputs without events, unique head holds inputs | drop inputs, invert head, skip validation, force position zero in two callers |
| 1090,1092–93 | 205 trim_scope (6): foreign keys stop the scan with exact pre-cutoff prefix count | broaden owner, include cutoff, bypass both owners, substitute cutoff |
| 1006,1091,1262 | landed replay_sequence (12), now also used by snapshot reads | miss gap, accept wrong run, ignore envelope on both paths |
| 1260–61,1263–64 | landed emergency_deny (5), replay_push_limit (4), queue_room (18) | damaged marker, over-limit push, wrong capacity/byte/retirement and caller values |
| 1098–1101 | fixed_width_lane_properties: every digit in every lane, truncations, offset overflow, unchanged bytes on failure | big endian independently in each reader and writer |
| 1102 | native envelope: all 480 one-bit header corruptions and valid foreign snapshot rejected | trust incoming magic instead of journal magic |
| 1103–06 | native header: independent layout, digest and CRC, round trips, every cut and extension through 256 bytes | swap sequence bytes, shift sequence read, shorten CRC prefix, shift digest |
| 1109 | native payload: all 257 prefixes of descending byte fixture concatenate and decode exactly | append header twice instead of payload |
| 1045–48,1052 | 206 index_identity (5): bind run and secondary field for status, workflow, action, header and inputs | substitute field, sequence or owner |
| 1075,1079 | 207 digest_binding (5): direct match or bounded matching artifact with verification evidence | skip digest, source or scan bound |
| 1054–56,1060–61,1063 | 208 retained_identity (4): direct reads require source, recovery relaxes source, admitted reads retain admission check | wrong owner, source, recovery mode or omitted admission |
| 1082 | 209 key_guard (3): nonzero run on construction and decode | reject first run, substitute run |
| 1076 | replay_push_limit also guards positive constructor limit | replace initial length |
| 1088,1094 | 210 status_byte (4): header codes and disjoint custom index range | shift boundary, misclassify byte |
| 1084 | queue_room also proves exact record and input charge with sticky overflow before reservation | omit charge or substitute accumulator |
| 1208–12,1215 | prefix, exact byte and slice bounds, big-endian run, sequence and snapshot keys | prefix substitution, ignore offsets, three endian swaps |

**Still open:** 64 of 95 prove rows (1000–1094 except the 31 listed), 105 of 121 byte rows
(1095–1215 except 1098–1106,1109,1208–12,1215), all 44 parent links (1216–1259).
1108 and 1213 lack the requested byte property even where a decision has a proof.
Extended journal_decode with canonical key re-encoding. No fuzz campaign run.


**Retained, not proof claims:** 1265–93 were labelled unused. Gate and pack APIs have lifecycle and
policy-dispatch tests. Catalog grant creation validates scoped requests. Registered conformance runs
`execute_suite`, `run_cases` checks value/count and capacity, and register opening checks metadata.
Issuance tests submit packed artifacts. Submission and retention read headers. Index and legacy wire
tests exercise index reads and parsing. `encode_key` uses `encode_key_into` in key tests. Lease tests
validate owners, and registry/table operations check entries, quarantine, capacity, claims and generations.
Kani PS004 uses `BatchBuilder::with_capacity`. Crash and retry DST fixtures use 1288–92. IPC process
recovery tests construct `FjallConfig`. 1294–1318 are stubs, constructors, accessors, forwarding,
fixed profile settings or diagnostics, not independent admission decisions.

**Runs:** Verus 0.2026.12.13.c2ee748, `--no-cheating`: 86 verified, 0 errors across these
15 suites. Focused mutation checks use the repository kernel checks and `dst-verus callers`
directly on changed copies: 72 killed, not the entire wiring gate for each mutant. Nine focused Flux
controls failed at the changed lines. Full Flux remains blocked by 37 trusted (70 checked).
Workspace formatting and production inner drift (89) passed.
Full production binding passed (89 production bodies, 75 fully pinned) using the local
`dst-verus` binary. In the actual `vb_storage` library with all features, 475 focused tests
passed (3 ignored) and strict library Clippy passed. Ten individual endian and key mutants
failed the intended native tests. All four tests passed after restoration. The final six header
and envelope mutations also failed their native checks, then all 201 codec tests passed.

Two earlier `cargo test --locked -p vb_storage` attempts timed out at 900 seconds after
2,028 and 1,890 passes respectively, with no observed failures. All-target Clippy failed in
existing tests including `frame_hydration_model`. No full test run on the final branch,
workspace test run, full mutation sweep, runtime model gate, Kani ledger edits, push or PR.
