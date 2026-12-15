# Rust DST release comparison

The measured code revision is 4b994b446. This directory contains all six alternating pairs of 100 Criterion samples for each of the three configured measurements. The checkout at adee33b0b supplied the baseline. The Rust collector in evidence/benchmark-tools verifies Cargo artifact metadata, binary hashes and fixture identity. It also confirms unmodified inputs after capture.

CPU 3 ran both sides. The host was shared with model checking on other CPUs. Hardware counters and the governor interface were unavailable. The separate Callgrind Ir and heaptrack profiles cover the process, including harness activity. The comparisons support the configured regression policy only. They do not measure cold database startup.

Logs have trailing whitespace removed. Each retained Criterion new directory had a byte-identical base directory that was omitted. See provenance.json for reproduction parameters.
