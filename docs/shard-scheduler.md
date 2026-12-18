# Shard scheduler

One shard owns each live run. Bound queues, active runs, frame pools, retries, fanout and timer batches. Never share mutable run state through a global lock.

Set `Runtime::set_shard_aggregate_capacity` per zero-based shard before submission and again before recovery. Limits are not journaled. A limit below current reservations is rejected without changing policy. Inspect `Runtime::shard_status`; shared tenant and global cost quotas are separate.

A queued submission can hold a cost charge before it owns an aggregate reservation. Admission uses the destination limit at dispatch, including after migration. Refusal consumes the command and refunds its queued charge. Make room, then resubmit or call `recover_and_resume` with the original run ID.

Recheck timer authority at dispatch. Storage-backed generations use schedule sequence numbers. Volatile generations must survive run-ID reuse and migration; low-level callers choosing their own tokens must keep them fresh.
