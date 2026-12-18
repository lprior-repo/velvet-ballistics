# Fjall storage

`vb_storage` owns persistence. See the [journal format and durability rules](storage-journal.md). Keep `FjallJournal::open`, `keyspace_options_for` and the `keyspace_declaration_completeness` test in sync.

| Profile | Use | Options |
| --- | --- | --- |
| Hot | Run headers, events, indexes, deny and acceptance records | Bloom 10 bits/key, no KV separation |
| Cold | Workflow source, IR, inputs, snapshots | KV separation at 4,096 bytes |
| Blob | Binary objects | KV separation at 1,024 bytes |

When upgrading Fjall, recheck the [torn-tail assumptions and WAL sync controls](deterministic-simulation.md#replay-and-minimize).
