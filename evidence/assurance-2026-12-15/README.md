# Assurance run of 2026-12-15

Raw logs from the assurance work described in
[`docs/release-evidence-matrix.md`](../../docs/release-evidence-matrix.md)
and [`docs/proof-gaps.md`](../../docs/proof-gaps.md). Each log starts with
the exact command and ends with `exit=<code> wall=<seconds>` and, where
recorded, the revision. The logs are unedited, so they contain the paths of
the build host they ran on.

| Directory | Revision | Contents |
|---|---|---|
| `baseline-8fbdb0ad/` | `8fbdb0ad` | Release gates and the default simulation campaign before this work |
| `main-91094e5a/` | `91094e5a` | The same gates after main advanced |
| `proof/` | `8fbdb0ad` and `91094e5a`, stated per log in `docs/proof-gaps.md` | TLC runs, fixture regeneration, Rust replays and Verus with release `0.2026.05.05.d03e906` |
| `proof-lead/` | `91094e5a` | Verus registry and production binding with release `0.2026.12.13.c2ee748` |
| `candidate/` | stated in each log | Gates on the release candidate |

Host: 2 vCPU, 7 GB RAM, Linux x86-64. Mutation testing and the live Beads
checks were skipped on the owner's instruction and are not in these logs.
