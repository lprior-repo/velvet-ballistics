# Deterministic simulation

Run `cargo dst check` from the workspace root with the pinned Rust toolchain.
The [dispatcher](../crates/workspace_tests/src/bin/dst/main.rs) runs seeded
simulations and boundary checks. Save the commit, command, failing case and
seed with any failure so another contributor can reproduce it.

## Reproduce a schedule

Run `cargo dst schedule 42` to inspect virtual-clock ordering for seed 42.
Substitute the failing schedule seed and keep the revision fixed while
investigating. For a recorded retry journal, use `cargo dst replay-retry FILE`
to compare the projected cases with Fjall. Use `cargo dst replay-ipc FILE`
for a recorded IPC durability trace.

## Check a candidate

Run `cargo dst release` for 4,096 runtime seeds and 64 workflow seeds.
Use `cargo dst verify` for the extended campaign with external verification
tools and mutation controls. Record which campaigns completed and any
missing tools in the release evidence.

## Extend the seed ranges

From a clean workspace root, run `bash scripts/dst-soak.sh 1 64 target/soak-1`
to test 64 windows with two workers. Window zero is reserved for the default
release seed ranges. Window N starts at runtime seed N × 4096 and workflow
seed N × 64. Each window covers 4096 runtime seeds and 64 workflow seeds.
The next run can start at window 65 with a fresh output directory.

The script stops on a failed worker or invalid receipt. Only a window with
a matching `.verified` file passed transcript verification. Its directory
contains the revision, plan, worker logs and exit statuses. From that
revision, use `bash target/soak-1/1-0.replay` to repeat window 1, worker 0.
Inspect stderr for wait-simulation coverage and failure diagnostics.
These seeded runs complement the separate storage and mutation campaigns
in the release and verification commands.
