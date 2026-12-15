# Interpreter performance after simplifying checked writes

Candidate f405e7dc465686b3f4ae5974d3a06f95f514877b was compared with adee33b0b on CPU 3. Each metric includes six interleaved pairs with 100 samples per round. Cargo built the candidate offline with a fresh target directory, the pinned compiler, two jobs and locked dependencies. The Rust collector checked source snapshots, build receipts, executable hashes and fixture identity. Replay checked the summaries, process instrumentation and policy inputs.

Two earlier captures, on 8346b3498 and 198804f1c, missed the single-step threshold at +4.03% and +3.91%. Those builds used byte-identical benchmark executables. This candidate removes eager error cleanup calls on successful interpreter steps. No timing samples were removed. Other builds and tests were idle during the final comparison. Host scheduling may still affect results. There was no governor interface and hardware counters were unavailable. Callgrind and heaptrack measure the whole process. Debug cold database latency is a separate gate.

Trailing whitespace was removed from text logs. All 180 Criterion base files matched the corresponding retained new files byte for byte.
