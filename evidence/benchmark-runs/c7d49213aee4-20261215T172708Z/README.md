# Two-run DST release comparison

The candidate is c7d49213a. The baseline is adee33b0b. Each metric uses all six interleaved pairs of Criterion measurements with 100 samples per round. The Rust collector checked source snapshots, build logs, executable hashes and fixture identity. An offline replay checked the recorded summaries, process instrumentation and policy inputs.

CPU 3 ran the measurements while other checks were pinned to CPUs 0–2. The host had no governor interface or accessible hardware counters. Callgrind simulated instruction counts and heaptrack allocation profiles include the whole benchmark process. This evidence covers the three configured regression thresholds only. Debug cold database latency is a separate release check.

The build command in provenance.json is the collector's standard reproduction command. The candidate build also used Cargo offline mode and three build jobs in place of two. It used a fresh target directory with the pinned compiler, locked dependencies and the same profile and flags. No timing samples were excluded.

Trailing whitespace was removed from text logs. All 180 Criterion base files matched the corresponding retained new files byte for byte.
