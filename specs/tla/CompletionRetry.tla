---- MODULE CompletionRetry ----
EXTENDS CompletionWatermark

\* Rebuild from the committed boundary, not the largest observed receipt.
\* Pending receipts and waiter registrations belong to the prior attempt.
Retry == /\ UNCHANGED <<boundary, drained>>
         /\ pending' = {} /\ waiters' = {}
         /\ reported' = 1..boundary
         /\ Step("retry", "Ok:")
RetrySpec == Init /\ [][Next \/ Retry]_vars
====
