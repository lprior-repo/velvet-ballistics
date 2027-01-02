# Undecided run cases

The approved sources do not determine these points, so no expected answer is asserted for them.

- The conformance guide requires each request's outcome but does not standardize the JSON encoding of Flow `result` and `variant` request outcomes. `FORMAT.md` therefore defines an explicit corpus encoding rather than claiming it is the engine's wire format.
- The specification leaves elapsed-time scheduling and the arrival order of independent external answers to recorded observations. A timeline must supply these facts; the sources do not derive them from the program alone.
- The specification does not define the adapter's settlement-bound duration, heartbeat and cleanup polling cadence, or the seed-to-UUID/random mapping. Cases requiring a concrete value at those points are omitted unless the timeline supplies the observation.
- The refund listing in Appendix D contains `secret=**redacted**`. The approved contract format requires a credential alias or null, but the redacted source does not reveal the alias. Its exact admitted contract and HTTP success case therefore cannot be derived without inventing source or contract text.
- Appendix D does not specify concrete reader rows, called-run results, task results, or person answers for the refund and nightly programs. Those observations must be supplied by a run case rather than inferred from the listings.
- The exact history record tags and serialized byte layout are not specified. `expect.history` is limited to semantic required record kinds, not byte-for-byte history fixtures.
