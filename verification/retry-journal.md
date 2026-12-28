# RetryJournal model and Fjall replay

This check compares every direct and single-event queued append after
each insertion-only history in the two bounded RetryJournal configurations.
It covers empty, partial and full histories, a row that would leave a hole and
independently varying ActionFailed payloads. The wider domain includes all
payloads from the smaller one. Totals count cases per configuration.

| Configuration | TLC generated | Distinct states | Histories | Cases | Insert | Exact accepted | Reject | Gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| RetryJournal | 6,929 | 433 | 21 | 336 | 40 | 36 | 252 | 8 |
| RetryJournal_test | 87,073 | 2,721 | 73 | 2,336 | 144 | 136 | 2,040 | 16 |

## Run from the repository root

Use Bash, Java 21 and the pinned Rust toolchain. Point `TLA2TOOLS_JAR` to
the TLA+ tools v1.8.0 release.

```bash
export TLA2TOOLS_JAR=/absolute/path/to/tla2tools.jar
bash scripts/check-retry-models.sh
```

Both `cargo dst verify` and `moon run :verify-dst-models` call this script.
After the baseline and mutation checks, the runner compiles the Rust
projector with `rustc`. It reuses the checked model and configuration
snapshots, then calls `cargo dst replay-retry` on the resulting file.
Expect eight detected projection mutations and 2,672 fresh runs in Fjall.
The runner removes its temporary directory on exit.

To keep the trace file for debugging, run the projection and replay by
themselves with the same `TLA2TOOLS_JAR` setting.

```bash
set -euo pipefail
work=$(mktemp -d)
work=$(realpath "$work")
mkdir "$work/baseline"
cp specs/RetryJournal.tla "$work/baseline/"
cp specs/RetryJournal{,_test}.cfg "$work/"
rustc --edition 2024 -Dwarnings verification/retry-journal-project.rs -o "$work/project"
"$work/project" "$work"
cargo dst replay-retry "$work/projection/retry-journal-traces.txt"
```

## What the check establishes

The wrapper calls both original actions and emits a row for each attempted
append with zero prior accepted or rejected duplicates. Each original
configuration retains its invariants and state constraint. The Rust projector
checks TLC completion, graph sizes and the sorted rows against an independent
enumeration. For each configuration, four negative controls swap results,
replace one input with another, corrupt the neighboring slot, and accept a gap. Each mutation
preserves totals and must fail the row comparison.

Each row contains eight decimal integers separated by spaces and terminated
by LF. In order these are the number of possible steps, two history slots in
insertion order, mode (0 direct, 1 queued), candidate, outcome (1 inserted,
2 exact accepted, 3 rejected, 4 refused for the hole before it), and stored events for sequences 0 and 1.
A zero event code denotes absence. A present event uses
`8 * seq + 4 * attempt + 2 * action + step` with one-based step and
zero-based model attempt and action. The replay maps those last two fields
to 1 and 2 in Rust.

Replay requires all 2,672 rows in ascending order by the first five
fields, with no repeated inputs. The file must fit within 128 KiB.
Each row uses a fresh run ID in a temporary Fjall database. History
inserts always use direct appends. The mode selects how to deliver
the candidate. Replay checks both decoded keys, contiguous replay
and the result of the candidate append. Queued cases also check pending
counts, high water and successful flush reports. The replay omits histories
with earlier duplicates, multiple events staged in one batch, other event
variants, concurrent appends, I/O faults and crash recovery. These bounds
limit what can be inferred about the full implementation.
