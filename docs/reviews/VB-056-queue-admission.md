# VB-056: queue admission and tick-room observations

Scope: the cancellation lattice and tick tests between 237ef1460 and fb2b7574a.

## Retired requests versus live, queued requests

Seven cancellation checks used to expect an accepted submission and a later
error on tick, even when retirement had already removed the ticket. Each now
calls retirement::check_retired_rejection with the actual result. It requires
RunNotFound immediately, command queue depth zero and a clean Ok(true) tick.
The surrounding journal and counter comparisons remain. Merely allowing either
timing would miss regressions in the live-ticket preflight.

The new queued_action_results_lose_to_earlier_retirement_at_tick exercises
both cancel and kill, while the ticket is still live. Both failure and completion
must enqueue successfully behind retirement. The next ticks must report
InvalidActionCompletion and RunNotFound, respectively. A late submission then
must be refused without changing the snapshot. ActionRace keeps 34 fixture rows
and separates these cases; both premature and late rejection violate Fifo.

## Real room observations

The range (0..=MAX_ROOM).rev() moved intact into visit_rooms. The original
selector still calls check_room for every room, requires a nonzero row count per
room and totals all 454 fixture rows. The additional observer checks the actual
queue room, installed cap and returned units at each of the 20 positions.

The new all(test, not(kani)) condition on the loop_step import makes that
journal-backed observer available to ordinary runtime tests, not symbolic
harnesses. No existing test or kernel assertion was put behind it. The pure
checks on each row still run separately; the runtime test adds a comparison
against real limits. The standalone Flux transition test has no shard and uses
only the independent arithmetic limits, not evidence of runtime execution.
Installing the collector capacity instead of its cap now fails on room zero.
