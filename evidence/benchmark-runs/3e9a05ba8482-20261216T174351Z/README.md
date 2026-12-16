# Performance check after the summary replay change

The Rust collector compared 3e9a05ba8482a1be481cb03bceb992b9d8b9242b with adee33b0b on CPU 3. The candidate includes summary replay of verified action results and a test that checks scheduled input slots across retries. The three existing benchmarks cover engine execution and IPC decoding. They do not measure cold restart latency.

The collector checked source snapshots, executable hashes, Cargo build records and the benchmark fixture. We kept the unchanged baseline executable and its original Cargo log. Cargo rebuilt the candidate offline with locked dependencies and the pinned nightly in a previously populated target directory. Each metric includes six interleaved pairs of 100 samples per round. All rounds were retained. Replay verified all three claims.

The other active test jobs used CPUs 0–2 and shared the four-core quota with the benchmark. No governor controls were available. Callgrind reports simulated user-mode instruction counts. Heaptrack and Callgrind measure the whole process. These figures should be interpreted as a regression check on this host.

Each of the 180 duplicate Criterion base files matched its retained new file byte for byte. Trailing whitespace was removed from text logs.
