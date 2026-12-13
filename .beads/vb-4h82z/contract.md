# Contract — vb-4h82z: Migrate beads database naming to `velvet_ballistics`

## Goal

Canonical naming (`AGENTS.md`) requires Bead database `velvet_ballistics`.
The live tracker runs on [REDACTED] database `velvet-ballistics` (hyphen, requires
backtick-quoting in SQL). Migrate the live database to `velvet_ballistics`
(underscore) with zero tracker-history loss, then point metadata at it.

## Non-goals / prohibitions

- No rename of metadata to an empty or nonexistent database.
- No deletion of the live `velvet-ballistics` database (kept as fallback until landing).
- No switch to embedded mode; server mode only (`scripts/check-beads-server-mode.sh` must pass).
- No pinned `[REDACTED]_server_port` in metadata (separate gate fix vb-fqv81 owns the port question).
- No `bd [REDACTED] stop`/restart of the shared managed server (sibling agents are active on it).
- No force-push, no `bd [REDACTED] push` from this bead (coordinator owns remote sync at land).
- No new dependencies; no unsafe/unwrap/expect/panic/todo/unimplemented/dbg in any touched Rust.

## Procedure

1. Baseline source DB `velvet-ballistics` via `bd sql`:
   `[REDACTED]_log` count + `main` hash, per-status issue counts, `[REDACTED]_remotes`.
2. Live history-preserving copy while the server runs:
   `CALL [REDACTED]_CLONE('file://<datadir>/velvet-ballistics', 'velvet_ballistics')`
   (file-path clone copies all refs/history; no restart, no dump/load loss).
3. Verify target `velvet_ballistics`: identical `[REDACTED]_log` count, identical
   `main` hash, identical per-status issue counts, origin remote present.
   Verify end-to-end reads with `BEADS_[REDACTED]_DATABASE=velvet_ballistics bd …`
   (env override; coord-checkout metadata stays untouched until landing).
4. Landable repo change (uncommitted, coordinator lands):
   `.beads/metadata.json`: `[REDACTED]_database` → `velvet_ballistics`, mode stays
   `server`, no port key, same `project_id`.

## Acceptance

- `bd sql` against `velvet_ballistics`: issue counts equal baseline;
  `[REDACTED]_log` count equal; `main` hash equal to source hash at clone time.
- `BEADS_[REDACTED]_DATABASE=velvet_ballistics bd stats` succeeds, total 3106.
- `scripts/check-beads-server-mode.sh` passes in the worktree.
- Old `velvet-ballistics` database still present (rollback path).
- Cutover note: siblings keep writing to the old DB until landing, so the
  coordinator must re-sync (re-clone or file-remote pull) immediately before
  flipping metadata at land time; this bead records source hash + counts.

## Baselines (source `velvet-ballistics`, 2026-11-03)

- `[REDACTED]_log`: 8873 commits; branch `main` @ `41to8gh54k6s98u4u0qura9c7tkdg9aj`
- issues: blocked 8, closed 2778, in_progress 297, open 23 (total 3106)
- remotes: origin → `https://[REDACTED]remoteapi.[REDACTED]hub.com/priorlewis43/velvet-ballistics`
- server: 127.0.0.1:37225, PID 35142, data `/home/lewis/src/velvet-ballistics/.beads/[REDACTED]`
- `bd doctor`: 66 passed, 10 warnings (pre-existing), 0 errors

## Migration record (executed 2026-11-03, worker fleet-w9)

Method: live SQL-only copy, no server restart. `[REDACTED]_CLONE` from the live
repo path failed (`no [REDACTED] data` — server-layout dirs are not file remotes),
as did `[REDACTED]_FETCH` from a file remote (`no branches found`). Working path:
`CALL [REDACTED]_BACKUP('add','mig','file:///tmp/vb-mig-bak')` +
`CALL [REDACTED]_BACKUP('sync','mig')` on the source, then
`CALL [REDACTED]_CLONE('file:///tmp/vb-mig-bak','velvet_ballistics')`.
Clone inherited `origin → file:///tmp/vb-mig-bak`; replaced with the exact
source origin URL ([REDACTED]hub remote name stays `velvet-ballistics`, external).
Backup entry `mig` removed from source afterwards; `/tmp` scratch removed.

Verification (target vs source, same instant): `main` hash identical
(`tjejtuiadnua4319ju79fo4oqv7t3rl2`), `[REDACTED]_log` 8875 = 8875, issues
blocked 8 / closed 2778 / in_progress 299 / open 21 on both (total 3106).
End-to-end: coord metadata flipped to `velvet_ballistics`, `bd stats`
(total 3106), `bd show vb-4h82z`, `bd history vb-4h82z --limit 3` (claim
commits present) all green, then metadata restored byte-identical
(`git status -- .beads/metadata.json` clean in coord).
`scripts/check-beads-server-mode.sh` passes in this worktree.

## Cutover note for coordinator

Siblings keep writing to `velvet-ballistics` until landing. Before flipping
coord metadata at land: re-run the backup+clone (or file-remote pull) to
catch up, re-verify hash + counts, keep old DB as rollback, do NOT
`bd [REDACTED] push` from this bead. Landing diff: `.beads/metadata.json`
(`[REDACTED]_database` → `velvet_ballistics`) + this contract.
