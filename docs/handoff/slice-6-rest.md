# Slice 6: command line, compiler, clean-up, tools, security

Repository: `lprior-repo/velvet-ballistics`. Start from the newest `origin/main` and merge it again before you push. List: `slice-6-items.tsv`, 73 problems that an audit found. One branch per group: `slice/rest-<group>`. Push it often, do not merge it. Claude reviews, tests and lands it.

| Group | Area | Items | Main places |
|---|---|---|---|
| A | Command line | 20 | `crates/velvet_ballistics` |
| B | Compiler | 7 | `crates/vb_compile`, `vb_validate`, `vb_yaml`, `vb_expr` |
| C | Clean-up | 11 | unused or misplaced code, several crates |
| D | Tests and gates | 28 | `crates/workspace_tests`, `scripts`, `.moon` |
| E | Security | 7 | approval gates, boundary checks |

The groups do not touch each other, so five agents can work at once. Inside a group: serious items first.

## How to do one item

1. **Read the code first.** The list comes from an audit of 25 December, and main has moved. If the problem is gone, or was never one, write that in the report with file and line. Rows that begin with "Suspected" are guesses: show the problem or refute it.
2. Write a test that fails because of the problem, through the real command, compiler call or gate. Keep the failing output.
3. Make the smallest change that removes the cause. Run the test again.
4. Do what `proof_needed` says. A decision becomes a small `const fn` with a Verus contract, pinned callers and a planted bug (see `slice-4-verus.md`, obligations PO-VERUS-300 to 349). A new state change becomes a TLA+ action that is replayed on the real code (see `slice-3-tla.md`).
5. A gate or check counts only when a planted violation makes it fail. Keep that violation as a test case of the gate.
6. One commit for each item, with its VB number.

## Not allowed

- Changing a stored or sent format: no reordered, renamed or removed fields or variants in anything serialized.
- Weakening, ignoring or deleting a test to get past it. If a test pins the wrong behaviour, give it the new exact expectation and say so in the report.
- `#[allow]`, `unwrap`, `expect`, `panic!`, indexing, `as` casts or unchecked arithmetic in production code. Functions stay within 25 logical lines, files within 300.
- Copies of production code in tests or proofs.
- Force-push, tags, releases.

## Leave alone

- `run_continuation`, `continuation_carrier`, `run_checkpoint`. Under `recovery` and `shard` change only the function that an item names, because Claude works there.
- VB-102 (`reduce`) and VB-103 (`finish: {result: 0}`): Lewis decides first.

## Done for a group

- [ ] Every item is fixed with a test, or refuted with file and line, or left open with the reason.
- [ ] `cargo fmt --all --check`, clippy with `-D warnings` for the crates you touched, and all tests of those crates pass.
- [ ] `scripts/check-panic-surface.sh`, `check-orphan-sources.sh`, `check-ignored-fallible-results.sh` and `check-workspace-assertions.sh` pass.
- [ ] A report of at most one page in `docs/reviews/slice-6-<group>.md`: item, cause, test, what you did not run.
