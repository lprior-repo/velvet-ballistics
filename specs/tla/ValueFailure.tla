---- MODULE ValueFailure ----
EXTENDS ValueLedger

\* Export post-End pool balances, not the intact store observed at refusal.
PoolNext ==
    /\ Next
    /\ IF event'[1] = "insert" /\ ~Ended
       THEN LET r == event'[2]
            IN PrintT("VBPOOL:" \o ToString(reserved) \o "|" \o ToString(held[r])
                \o "|" \o ToString(event'[3]) \o "|"
                \o (IF phase'[r] = "failed" THEN "Refused" ELSE "Stored")
                \o "|" \o ToString(reserved'))
       ELSE TRUE
PoolSpec == Init /\ [][PoolNext]_vars /\ Fairness
====
