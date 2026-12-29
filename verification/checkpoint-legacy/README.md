# Checkpoint compatibility probe

Run `verification/checkpoint-legacy/run.sh --cargo` from the repository root
with Bash, Python 3.9+, Git, tar, cp, Cargo and rustc on PATH. Use a native
host build and a checkout with commit `b69c7ec1f3ac0f9ffc1f0a21dce592fb91312006`
(the parent of the checkpoint keyspace change). A shallow CI checkout may
need additional history. The runner never fetches or switches revisions.

The Cargo mode requests one locked `vb_runtime` library build. It reuses
Cargo's cache and selects the reported artifacts rather than globbing stale
builds. It does not build a second dependency tree for the historical reader.
The reader's four first-party crates are compiled from pinned Git sources in
a temporary directory, with the same third-party dependencies as the writer.
This tests old application code, not a historical toolchain or Fjall downgrade.

For a warm, unambiguous native debug build, run the script without arguments
instead. It reads `${CARGO_TARGET_DIR:-target}/debug/deps`. The original
`run.sh DEPS WRITER_RLIBS` form also works for split caches. Warm modes trust
the supplied writer artifacts, so use `--cargo` when freshness matters.
Missing history, missing or ambiguous libraries, an absent test selector, or
a reader that creates the checkpoint keyspace on either control are failures.
