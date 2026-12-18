# In-memory runtime

`vb_core` executes immutable `CompiledWorkflow` against a `RunFrame` with numeric `StepIdx` and `SlotIdx`, slot values, taints and an executed-step counter. `step_once` advances one node. `run_until_blocked` requires a nonzero `StepBudget`; stop at suspension, exhaustion, error or completion.

Keep storage, unbounded queues and string-keyed lookup out of the engine. A scheduler yield is not a new attempt. Preserve charges, taint and pending authority across [shard ticks](shard-scheduler.md) and [recovery](compiled-ir.md#input-admission).
