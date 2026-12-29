---- MODULE StartupRetryTail ----
EXTENDS StartupDiscovery

\* Both histories: header, acceptance, admission, failure, checkpoint,
\* RunRetried, step on attempt 2, then a finish on attempt 1 (T) or 2 (C).
RetryInit == /\ kinds = <<"T", "C">>
             /\ badKey = FALSE
             /\ at = 1
             /\ report = [r \in Runs |-> "-"]
             /\ end = "-"
RetrySpec == RetryInit /\ [][Next]_vars /\ ScanFairness
RetryProgress == <>(end = "K" /\ report = <<"L", "O">>)
====
