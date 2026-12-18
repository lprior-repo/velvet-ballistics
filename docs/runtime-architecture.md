# Runtime architecture

- **Cold:** `vb_yaml`, `vb_validate`, `vb_expr` and `vb_compile` validate bounded source and lower names, action IDs and bytecode into [compiled IR](compiled-ir.md). Never interpret YAML or resolve source names in the hot path.
- **Execution:** `vb_core` advances [numeric frames](in-memory-runtime.md). `vb_runtime` owns [shards](shard-scheduler.md), bounded queues, timers and action dispatch. No per-step tasks or global run lock.
- **Adapters:** `vb_ipc` handles [binary Unix IPC](binary-ipc.md); `vb_storage` owns the [journal](storage-journal.md). JSON and HTTP stay outside execution.

Use the [workspace map](../README.md#workspace) to find code. Require benchmarks for performance claims and [replay evidence](deterministic-simulation.md) for transition changes.
