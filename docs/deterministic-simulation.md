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
