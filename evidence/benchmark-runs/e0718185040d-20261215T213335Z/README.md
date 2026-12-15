# Performance check for the distributed DST verifier and retry replay

Candidate e0718185040dd0ea11de4c159406e1257e2dbfd1 was compared with adee33b0b on CPU 3. The changes from a106c6884 affect the DST harness, release checks, documentation and timestamp tests. No production library or benchmark source changed.

For each metric the Rust collector retained six interleaved pairs with 100 samples per round. It checked both source snapshots, Cargo build records, fixture identity and executable hashes. We reused the unchanged baseline binary and its original JSON build log. Cargo rebuilt the candidate offline in a fresh target directory with the pinned nightly, two jobs and locked dependencies. Replay checked the summaries and instrumentation. No timing samples were removed.

CPU 3 has no other listed thread sibling. Other active release tasks were assigned CPUs 0–2 during capture. These jobs shared the host and the four-core quota, and the cgroup reported throttling in 1,174 of 4,057 periods. The candidate benchmark executable matched the one used for f405e7dc4 byte for byte. Scheduling can affect timing differences between captures. We make no speedup claim. No governor interface was available. Instruction counts are Callgrind simulations. Heaptrack and Callgrind measure the whole process. Debug cold database latency is a separate gate.

Trailing whitespace was removed from text logs. All 180 Criterion base files matched the corresponding retained new files byte for byte.
