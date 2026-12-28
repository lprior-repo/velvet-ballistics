# Storage decisions E: partial results

Row numbers are physical lines of `slice-4-decisions.tsv` (header = 1). Base `85a7bfbaa`.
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
| 1006,1091,1262 | landed replay_sequence (10), now also used by snapshot reads | miss gap, accept wrong run, ignore envelope on both paths |
| 1260–61,1263–64 | landed emergency_deny (5), replay_push_limit (4), queue_room (10) | damaged marker, over-limit push, wrong capacity/byte/retirement and caller values |
| 1098–1101 | fixed_width_lane_properties: every digit in every lane, truncations, offset overflow, unchanged bytes on failure | big endian independently in each reader and writer |

**Still open:** 82 of 95 prove rows (1000–1094 except the 13 listed), 117 of 121 byte rows
(1095–1215 except 1098–1101), all 44 parent links (1216–1259). These lack complete
row-specific evidence here. In particular 1084 has a proved place check but not a complete
byte fold. 1108 already has a proved successor and overflow mutant, but no new boundary property.
The existing `fuzz_binary_payload_boundary` reaches the header readers. No fuzz campaign run.

**Retained, not proof claims:** 1265–93 were labelled unused. Gate and pack APIs have lifecycle and
policy-dispatch tests. Catalog grant creation validates scoped requests. Registered conformance runs
`execute_suite`, `run_cases` checks value/count and capacity, and register opening checks metadata.
Issuance tests submit packed artifacts. Submission and retention read headers. Index and legacy wire
tests exercise index reads and parsing. `encode_key` uses `encode_key_into` in key tests. Lease tests
validate owners, and registry/table operations check entries, quarantine, capacity, claims and generations.
Kani PS004 uses `BatchBuilder::with_capacity`. Crash and retry DST fixtures use 1288–92. IPC process
recovery tests construct `FjallConfig`. 1294–1318 are stubs, constructors, accessors, forwarding,
fixed profile settings or diagnostics, not independent admission decisions.

**Runs:** 55 verified, 0 errors across these ten suites with `--no-cheating`. The focused
mutation run used the repository kernel checks and `dst-verus callers` directly on changed
copies: 39 rejected. Five new Flux controls failed at the changed lines. The byte property
passed and rejected four swaps in a standalone Rust harness using the production file with
local error/constant scaffolding. Full wiring, inner drift (84) and workspace formatting passed.
Full binding stops in existing `queue_crash` (`ISet` absent from installed Verus 0.2026.05.05).
Full Flux stops at 37 trusted (62 checked). All-target clippy fails in `frame_hydration_model`.
No workspace test run, full mutation sweep, runtime model gate, Kani changes, push or PR.
