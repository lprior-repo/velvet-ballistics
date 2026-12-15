# Rust performance evidence collector

Run from the root of a Linux development checkout with both commits available. The collector needs the pinned Rust nightly, an existing debug build of serde_json in target/debug/deps, Git, GNU coreutils, find, taskset, heaptrack and heaptrack_print. The build examples also use jq. The default measurement requires hardware user instruction counters at 100% duty and the performance CPU governor. With --callgrind the collector records Valgrind's simulated Ir separately and reports when the governor interface is missing.

## Prepare two immutable builds

Use a separate clean checkout and fresh Cargo target directory for each revision. Keep both source trees until validation finishes. The workspace lockfile and the benchmark target must be present. Choose a new absolute prefix for the pair. Supply A in the baseline checkout and B in the candidate checkout. Run this block once in each checkout, setting side accordingly.

```bash
set -euo pipefail
prefix=/tmp/vb-bench
side=A
log="$prefix$side.json"
bin="$prefix-$side"
test ! -e "$log" && test ! -e "$bin" && test ! -e "$bin.sha256" || exit 1
RUSTFLAGS=-Dwarnings CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 \
  CARGO_TARGET_DIR="$(mktemp -d)" cargo bench --locked --no-run \
  -p velvet-ballistics-workspace-tests --bench velvet_ballistics \
  --message-format=json >"$log"
exe=$(jq -ers '
  [.[] | select(.target.kind == ["bench"] and
                .target.name == "velvet_ballistics" and
                .fresh == false and .executable != null)] |
  if length == 1 then .[0].executable else error("expected one new benchmark") end
' "$log")
install -m 500 "$exe" "$bin"
sha256sum "$bin" >"$bin.sha256"
```

The caller is responsible for supplying the binary from that exact build and preserving the original Cargo JSON stream. The collector verifies recorded SHA-256 values and tracked benchmark inputs before and after capture. It cannot establish the origin of an independently substituted executable and checksum.

## Collect and verify

Run in the candidate checkout. Set BASE to the full SHA of the older commit and choose an available CPU. Keep the CPU and its SMT siblings idle. Profiling and timing run sequentially. The output parent must exist and the output directory must be new.

```bash
set -euo pipefail
RUSTFLAGS=-Dwarnings cargo build --locked --all-features \
  -p velvet-ballistics-workspace-tests --bin benchmark-policy
install -m 500 target/debug/benchmark-policy /tmp/benchmark-policy
args=(--baseline "$BASE" --candidate "$(git rev-parse HEAD)" --cpu 3 \
      --output /tmp/vb-bench-new --prebuilt-prefix /tmp/vb-bench \
      --policy-binary /tmp/benchmark-policy --callgrind)
bash evidence/benchmark-tools/capture.sh --preflight "${args[@]}"
bash evidence/benchmark-tools/capture.sh "${args[@]}"
bash evidence/benchmark-tools/capture.sh --replay /tmp/vb-bench-new
```

Preflight validates build receipts, tracked input bytes and host metadata. It never launches either benchmark. Capture runs six alternating A/B pairs for each metric and retains all 100 samples per round. The collector compares fixture identity and Criterion estimates against individual observations. It records percentiles of 600 sample averages in picoseconds and measures whole-process instruction and allocation counts in separate runs. The policy executable checks all three claims against contracts/perf-budget.yaml in an isolated checkout of the candidate.

After success, bundle/evidence contains the staged claims and raw Criterion outputs. Retain instrumentation alongside bundle for offline replay. Replay recalculates the summaries, checks the Callgrind PID and Ir counts or the perf duty fraction, reconciles allocation counts with histogram bytes and verifies trace hashes and claim fields. It neither reruns performance measurements nor evaluates the policy. A release receipt also needs a successful policy.log. Do not merge partial or failed captures.
