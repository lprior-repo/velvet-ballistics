# Performance check for scalar recovery and wait simulations

The Rust collector compared dd6ba1a525a80b2d1d4b0fd39c29e19935442bee with adee33b0b on CPU 3. The workload is unchanged. The candidate adds scalar recovery at a completed step, including gate and retained input histories, and strengthens deterministic simulation checks.

The collector verified both source snapshots, the Cargo build records, the benchmark fixture and executable hashes. We used the unchanged baseline binary with its original build log. Cargo rebuilt the candidate offline with the pinned nightly and locked dependencies in a previously populated target directory. Each metric includes six interleaved pairs with 100 samples per round. All rounds were retained. Replay verified the three claims.

CPU 3 has no other listed thread sibling. Other active test jobs used CPUs 0–2. The shared four-core quota and lack of governor controls limit the timing comparison. Callgrind reports simulated user-mode instructions. Callgrind and Heaptrack cover the whole process. The three workloads do not measure cold recovery latency.

The 180 Criterion base files matched their corresponding retained new files byte for byte. Trailing whitespace was removed from text logs.
