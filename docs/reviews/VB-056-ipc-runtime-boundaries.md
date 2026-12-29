# VB-056: IPC frames and durable runtime boundaries

Review of the additional test changes from f9a198974 to 22074cb21 against
base e1c2ebb62. The replay-comparisons review covers the preceding batch.

- IPC client: replacing windows of width two and numeric indexing with
  destructured array windows compares the same adjacent sequence numbers in
  strict increasing order. The assertions for drops and retained events stay.
- IPC basic and frame tests: setup that previously asserted Ok and then
  destructured it now propagates the error with context, or explicitly checks
  is_ok before destructuring. Err cannot fall through as success. Equality
  checks still distinguish wire fields, invalid magic, and full queues. The
  isolated wrong-magic, FIFO and length controls failed as intended.
- Durable retry: the same two actions have successors 1 and 2, respectively.
  Scanning a rest slice counts writes before X, skipping the checkpoint K;
  R or no X still gives the sentinel. Its tail after the current letter is
  rest[1..], not the entire history. The old and new bounds agreed on 968
  suffixes. No model row was removed (70 histories).
- Timer authority: checked deadlines fail the case on overflow, without
  filtering generated inputs. The positive self-match uses the same instant
  as construction. The property also passed 4,096 generated cases.
- Value failure: the same pool thirds times CAP/3 and total 2*CAP are checked
  before and after the append. Exact divisibility requires Some(0), and bad
  padding or reservation arithmetic fails the test. All 16 unique rows remain.
- Backpressure: all three capacity-seven constructions propagate setup errors
  instead of asserting false and returning. Depth five must not warn, the first
  warning must occur at six, and a full queue must have warned.
