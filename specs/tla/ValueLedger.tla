---- MODULE ValueLedger ----
EXTENDS Naturals, Sequences, TLC

\* The memory of a shard's runs in units of a third of one run's bound. A run
\* reserves its whole bound when it is accepted, asks before every insert, and
\* gives the reservation back when it ends. A restart rebuilds the ledger from
\* the stored runs alone. Nesting depth and edges follow the same insert rule.
CONSTANTS Runs, Bound, Limit, Sizes

VARIABLES phase, held, reserved, restarted, event
vars == <<phase, held, reserved, restarted, event>>

Row(kind, before, asked, outcome, after) ==
    PrintT("VBROW:" \o kind \o "|" \o ToString(before) \o "|" \o ToString(asked)
           \o "|" \o outcome \o "|" \o ToString(after))
Within(used, added, limit) == used + added <= limit

Init == /\ phase = [r \in Runs |-> "waiting"]
        /\ held = [r \in Runs |-> 0]
        /\ reserved = 0
        /\ restarted = FALSE
        /\ event = <<"none", 0, 0>>

Submit(r) ==
    /\ phase[r] = "waiting"
    /\ Row("Submit", reserved, Bound,
           IF Within(reserved, Bound, Limit) THEN "Accepted" ELSE "Refused",
           IF Within(reserved, Bound, Limit) THEN reserved + Bound ELSE reserved)
    /\ Within(reserved, Bound, Limit)
    /\ phase' = [phase EXCEPT ![r] = "live"]
    /\ reserved' = reserved + Bound
    /\ event' = <<"submit", r, 0>>
    /\ UNCHANGED <<held, restarted>>

End(r, how) ==
    /\ phase' = [phase EXCEPT ![r] = how]
    /\ held' = [held EXCEPT ![r] = 0]
    /\ reserved' = reserved - Bound
    /\ UNCHANGED restarted

Insert(r, size) ==
    /\ phase[r] = "live"
    /\ event' = <<"insert", r, size>>
    /\ IF Within(held[r], size, Bound)
       THEN /\ Row("Insert", held[r], size, "Stored", held[r] + size)
            /\ held' = [held EXCEPT ![r] = @ + size]
            /\ UNCHANGED <<phase, reserved, restarted>>
       ELSE /\ Row("Insert", held[r], size, "Refused", held[r])
            /\ End(r, "failed")

Finish(r) == phase[r] = "live" /\ End(r, "finished") /\ event' = <<"finish", r, 0>>

\* Every live run is stored. The new process takes them back one at a time.
Restart ==
    /\ ~restarted
    /\ restarted' = TRUE
    /\ phase' = [r \in Runs |-> IF phase[r] = "live" THEN "stored" ELSE phase[r]]
    /\ reserved' = 0
    /\ event' = <<"restart", 0, 0>>
    /\ UNCHANGED held

Recover(r) ==
    /\ phase[r] = "stored"
    /\ phase' = [phase EXCEPT ![r] = IF held[r] <= Bound /\ Within(reserved, Bound, Limit)
                                     THEN "live" ELSE "lost"]
    /\ reserved' = IF phase'[r] = "live" THEN reserved + Bound ELSE reserved
    /\ event' = <<"recover", r, 0>>
    /\ UNCHANGED <<held, restarted>>

Recovering == \E r \in Runs : phase[r] = "stored"
Ended == \A r \in Runs : phase[r] \in {"finished", "failed"}
Next == \/ \E r \in Runs : Recover(r)
        \/ Ended /\ UNCHANGED vars
        \/ ~Recovering /\ (\/ Restart
                          \/ \E r \in Runs : Submit(r) \/ Finish(r) \/ \E s \in Sizes : Insert(r, s))
Fairness == \A r \in Runs : WF_vars(Recover(r)) /\ SF_vars(~Recovering /\ Submit(r))
                            /\ SF_vars(~Recovering /\ Finish(r))
Spec == Init /\ [][Next]_vars /\ Fairness

RECURSIVE Sum(_)
Sum(S) == IF S = {} THEN 0 ELSE LET r == CHOOSE x \in S : TRUE IN held[r] + Sum(S \ {r})

TypeOK == /\ phase \in [Runs -> {"waiting", "live", "stored", "lost", "finished", "failed"}]
          /\ held \in [Runs -> Nat] /\ reserved \in Nat /\ restarted \in BOOLEAN
\* What the process really holds, whatever the ledger says.
MemoryFits == Sum(Runs) <= Limit
\* A run that was accepted comes back after a restart.
NoneLost == \A r \in Runs : phase[r] # "lost"
\* An idle shard has given everything back.
NothingLeaks == (\A r \in Runs : phase[r] \notin {"live"}) => reserved = 0
\* A run ends badly only by its own request, and no other run changes with it.
FailsAlone == [][\A r \in Runs : (phase[r] = "live" /\ phase'[r] = "failed") =>
    /\ event'[1] = "insert" /\ event'[2] = r
    /\ \A o \in Runs \ {r} : phase'[o] = phase[o] /\ held'[o] = held[o]]_vars
\* The exported refusal observes the intact store before End releases it.
InsertAccounting == [][event'[1] = "insert" =>
    LET r == event'[2]
        total == held[r] + event'[3]
    IN IF total <= Bound
       THEN phase' = phase /\ reserved' = reserved /\ held' = [held EXCEPT ![r] = total]
       ELSE phase'[r] = "failed" /\ held'[r] = 0 /\ reserved' + Bound = reserved]_vars
Progress == <>Ended
====
