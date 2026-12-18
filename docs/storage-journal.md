# Fjall journal

- Event key: `0x11 | RunId:u64 BE | EventSeq:u64 BE` (17 bytes). Big-endian keys preserve scan order. Per-run replay requires contiguous sequences.
- Value: 60-byte little-endian envelope followed by a Postcard `JournalEvent`. Bytes `24..56` hold the BLAKE3 payload digest; `56..60` hold CRC32C over `0..56`. Do not reuse the [24-byte IPC header](binary-ipc.md).
- Event keys are immutable. Direct duplicate appends fail. A queue can retire an identical redelivery without inserting a new row; its flush count is not a count of new keys. Never split an atomic group.
- `none` skips durable writes. `append_journaled` has no caller-visible sync barrier. `append_strict` requires `PersistMode::SyncAll` before success. An IPC enqueue acknowledgement is not a commit.
- Snapshots do not prove pending authority. Preserve [artifact and input bindings](compiled-ir.md) and [replay history](deterministic-simulation.md#replay-and-minimize).
- `incident` reports abandoned actions as `unknown`. Check the external system before retry or compensation.
