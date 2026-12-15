# Performance check for strict timer recovery

Candidate e6c7e7856d65ea6cfa9990d59921bbabd083c125 was compared with adee33b0b on CPU 3. This revision updates scalar wait replay, shares the checked timer generation calculation between scheduling and recovery, and extends the strict DST and proof checks. The benchmark workload is unchanged.

For each metric the Rust collector retained six interleaved pairs with 100 samples per round. It checked both source snapshots, Cargo build records, fixture identity and executable hashes. We reused the unchanged baseline binary and its original JSON build log. Cargo rebuilt the candidate offline in a fresh target directory with the pinned nightly, two jobs and locked dependencies. Replay checked the summaries and instrumentation. No timing samples were removed.

CPU 3 has no other listed thread sibling. Other active release tasks were assigned CPUs 0–2 during capture. These jobs shared the host and the four-core quota, so residual contention can affect timings. No governor interface was available. Instruction counts are Callgrind simulations. Heaptrack and Callgrind measure the whole process. Debug cold database latency is a separate gate.

Trailing whitespace was removed from text logs. All 180 Criterion base files matched the corresponding retained new files byte for byte.
