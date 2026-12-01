# Fjall Storage

Fjall is the embedded persistence layer. The runtime core remains in memory; persistence behavior is controlled by durability profile.

## Current Scope

`vb-storage` owns the Fjall journal boundary. Current storage writes compact postcard-encoded `JournalEvent` values into an `events` keyspace.

Current event key:

```text
[0x11 | RunId_u64_be | EventSeq_u64_be] = 17 bytes
```

Big-endian encoding of Fjall numeric key fields preserves ordered replay by run
and sequence. Stored values use the separate 60-byte little-endian record
envelope with a BLAKE3 payload digest and CRC32C header checksum before the
Postcard payload.

## Current Events

```text
RunAccepted { run, seq, workflow }
StepStarted { run, seq, step }
StepSucceeded { run, seq, step, output }
RunFinished { run, seq, result }
```

## Current APIs

```text
append_journaled
append_strict
persist_strict
```

Duplicate `(RunId, EventSeq)` appends are rejected inside the journal instance. Replay requires contiguous per-run sequence numbers.

## Target Keyspaces

```text
workflow_source
compiled_ir
run_header
run_event
run_snapshot
blob
index_status
index_workflow
```

## Durability Profiles

```text
volatile   no Fjall writes during run execution
snapshot   async snapshots/checkpoints
journaled  compact events queued to a Fjall writer with group commit
strict     selected critical events synchronously persisted
```

Strict mode is slower and used when durability matters more than wall-clock latency.

## Keyspace Profiles

Fjall keyspaces use three performance profiles defined in `vb-storage`:

- **Hot**: Bloom filter (10 bits/key), no KV separation. Used for `run_header`, `run_event`, `index_status`, `index_workflow`, `index_action`, `emergency_deny`, and `artifact_acceptance`. Optimized for high-throughput point reads and writes.
- **Cold**: KV separation (4096-byte threshold), default bloom filter. Used for `workflow_source`, `compiled_ir`, `run_inputs`, and `run_snapshot`. Optimized for larger, less frequently accessed values.
- **Blob**: KV separation (1024-byte threshold). Used for the `blob` keyspace. Optimized for binary object storage.

The `keyspace_options_for` function in `vb-storage` maps `KeyspaceProfile` enum variants to their Fjall options. All keyspaces declared in `FjallJournal::open()` are verified by the `keyspace_declaration_completeness` integration test in `vb-storage/tests/`.
