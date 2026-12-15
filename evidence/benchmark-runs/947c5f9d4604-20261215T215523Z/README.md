# Performance check for the typed diagnostic registry test

Candidate 947c5f9d4604fa4a0de602b6e197795f5fd9c256 was compared with adee33b0b on CPU 3. The change from b3afd7649 adds exhaustive registry coverage for typed numeric diagnostic codes. No production library or benchmark source changed.

For each metric the Rust collector retained six interleaved pairs with 100 samples per round. It checked both source snapshots, Cargo build records, fixture identity and executable hashes. We reused the unchanged baseline binary and its original JSON build log. Cargo rebuilt the candidate offline in a fresh target directory with the pinned nightly, two jobs and locked dependencies. Replay checked the summaries and instrumentation. No timing samples were removed.

CPU 3 has no other listed thread sibling. Other active release tasks were assigned CPUs 0–2 during capture. These jobs shared the host and the four-core quota, and the cgroup reported throttling in 2,031 of 4,117 periods. The candidate executable matched the earlier e07181850 benchmark byte for byte. We make no speedup claim. No governor interface was available. Instruction counts are Callgrind simulations. Heaptrack and Callgrind measure the whole process. Debug cold database latency is a separate gate.

Trailing whitespace was removed from text logs. All 180 Criterion base files matched the corresponding retained new files byte for byte.
