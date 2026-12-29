# Slice 6 D: inventory evidence

**VB-195.** `validate_closed_children` already rejected zero closed children and
`validate_catalog` already required files. But the catalog test created missing
Markdown reports containing only `catalog evidence fixture`. A real report from
002 substituted for 001 also passed before this change. The catalog now executes
the KYYF public scenarios, publishes their reports atomically and checks the
scenario, bead, surface, target, result and presence of observations. The
traceability table remains a distinct report. The normal test entry point is
`cargo test -p velvet-ballistics-workspace-tests --test vb_hxm0_acceptance_catalog`.
It now exercises the runtime, storage and CLI even when run by itself.

**VB-250, partial.** `blocker-closure-evidence` in `.moon/tasks/all.yml` invokes
`scripts/check-vb-jpq7-closure-evidence.sh`, which runs the `closure-evidence`
binary. Every manifest row reaches `validate_raw_log` through `validate_row_shape`.
The binary's `--self-test` now plants mixed, stale, partial and contradictory
headers, a stale revision, cached-only output, a failed result, missing/truncated
results and inconsistent totals. These passed before the corresponding fixes.
Concurrent self-tests use isolated scratch directories. The old four-binding
logs remain supported. Additional metadata is checked when present. This does
not authenticate a log or infer arbitrary commands' output from free-form
summaries. No historical S19 raw logs were located, so their quality claims
remain unverified.

Focused rustc runs used local sources and cached dependencies, not a workspace
build. Closure CLI 41 passed, closure binary 47 passed, self-test passed.
Catalog units 5 passed. Catalog integration 32 passed including the 16 KYYF
cases, which also passed standalone concurrently against a cached real CLI.
The designated build directory had disappeared, so these runs used available
cached libraries and CLI rather than a verified current-revision runtime.
No live tracker, Moon run, full Cargo suite, clippy or workspace source gates.
