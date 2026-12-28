---- MODULE StrictTimerRecovery ----
EXTENDS Naturals, Sequences, FiniteSets

\* strict_timer_dst.rs: one strict run, attempt 1, equal due instants.
\* Start after SetConst and the first WaitUntil have committed. Positions
\* in the journal are one-based, hence a schedule's position is seq + 1.
\* X cuts the tick after a durable resolution by refusing its entire next
\* batch. This consumes one of two restart opportunities and requires cold
\* recovery. R may also interrupt either pending wait or reopen a terminal
\* run. No torn writes, manual resume, cancellation or competing commands.
\* A deadline row goes before each schedule, in its batch. The clock that gives it
\* meaning, and that a restart does not move a deadline, are in tla/WaitDeadline.

VARIABLES journal, live, paused, refused, restarts, label
vars == <<journal, live, paused, refused, restarts, label>>

First == <<"Accepted", "Admission", "Compatibility", "BudgetOrigin",
           "Start0", "Slot0", "Success0", "Start1", "Deadline1", "Schedule1">>
Frame(pc, charged, token, done) ==
    [pc |-> pc, charged |-> charged, token |-> token, done |-> done]

Init ==
    /\ journal = First
    /\ live = Frame(1, 2, Len(First), FALSE)
    /\ paused = FALSE
    /\ refused = FALSE
    /\ restarts = 0
    /\ label = "Init"

\* Reconstruct from committed evidence alone. A resolution advances the
\* PC without StepSucceeded. Charge starts, including the suspended step.
Positions(h, tags) == {i \in DOMAIN h : h[i] \in tags}
Cold(h) ==
    LET starts == Positions(h, {"Start0", "Start1", "Start2", "Start3"})
        resolved == Positions(h, {"Resolved1", "Resolved2"})
        pending == {i \in Positions(h, {"Schedule1", "Schedule2"}) :
            ~(\E j \in DOMAIN h : i < j /\
                <<h[i], h[j]>> \in {<<"Schedule1", "Resolved1">>,
                                   <<"Schedule2", "Resolved2">>})}
        token == IF pending = {} THEN 0 ELSE CHOOSE i \in pending : TRUE
    IN Frame(1 + Cardinality(resolved), Cardinality(starts), token,
             Positions(h, {"Finished"}) # {})

\* Drive from a resolved wait. Only a committed batch publishes its charge
\* and token. Compute the token from the append cursor and batch offset.
Drive(h, f) ==
    /\ f.token = 0 /\ ~f.done
    /\ IF f.pc = 2
       THEN /\ journal' = h \o <<"Start2", "Deadline2", "Schedule2">>
            /\ live' = Frame(2, f.charged + 1, Len(h) + 2 + 1, FALSE)
       ELSE /\ f.pc = 3
            /\ journal' = h \o <<"Start3", "Success3", "Finished">>
            /\ live' = Frame(3, f.charged + 1, 0, TRUE)

Resolve(fail) ==
    LET row == IF live.pc = 1 THEN "Resolved1" ELSE "Resolved2"
        h == Append(journal, row)
        f == Frame(live.pc + 1, live.charged, 0, FALSE)
    IN /\ IF fail
          THEN /\ ~refused /\ restarts < 2
               /\ journal' = h /\ live' = f
               /\ label' = IF f.pc = 2 THEN "XG" ELSE "XH"
          ELSE /\ Drive(h, f)
               /\ label' = IF live'.done THEN "F0" ELSE "F2"
       /\ paused' = fail
       /\ refused' = (refused \/ fail)
       /\ UNCHANGED restarts

\* The first capture can be presented again after restart or completion.
Deliver(token, fail) ==
    /\ ~paused /\ token # 0
    /\ IF token = live.token
       THEN Resolve(fail)
       ELSE /\ ~fail
            /\ label' = IF live.done THEN "S0" ELSE "S2"
            /\ UNCHANGED <<journal, live, paused, refused, restarts>>

\* Crash, discard the frame, reopen and execute one recovery tick.
\* Terminal runs have no tick. An open wait is restored without refiring.
Restart ==
    LET f == Cold(journal)
    IN /\ restarts < 2
       /\ restarts' = restarts + 1
       /\ IF f.done \/ f.token # 0
          THEN /\ live' = f /\ UNCHANGED journal
          ELSE Drive(journal, f)
       /\ paused' = FALSE /\ UNCHANGED refused
       /\ label' = IF live'.done THEN "R0"
                   ELSE IF live'.pc = 1 THEN "R1" ELSE "R2"

\* Weak fairness only for recovery of a refused batch or service of a due
\* timer. Faults are optional and finite. Rejected stale deliveries may loop.
Service == IF paused THEN Restart ELSE Deliver(live.token, FALSE)
Next ==
    \/ Service
    \/ ~paused /\ Restart
    \/ Deliver(live.token, TRUE)
    \/ live.pc # 1 /\ Deliver(Len(First), FALSE)

Spec == Init /\ [][Next]_vars /\ WF_vars(Service)

\* Independent legal batch boundaries. No partial drive batch may survive.
Full == First \o <<"Resolved1", "Start2", "Deadline2", "Schedule2", "Resolved2",
                   "Start3", "Success3", "Finished">>
Boundaries ==
    /\ Len(journal) \in {10, 11, 14, 15, 18}
    /\ journal = SubSeq(Full, 1, Len(journal))
    /\ paused = (Len(journal) \in {11, 15})
    /\ restarts \in 0..2 /\ refused \in BOOLEAN
    /\ paused => (refused /\ restarts < 2)
Agreement == live = Cold(journal)
Persistence ==
    [][/\ Len(journal') >= Len(journal)
       /\ SubSeq(journal', 1, Len(journal)) = journal
       /\ (label' \in {"R1", "R2", "R0"} /\ ~paused) =>
               UNCHANGED <<journal, live>>]_vars
StaleRejected ==
    [][live.pc # 1 /\ Deliver(Len(First), FALSE) =>
         UNCHANGED <<journal, live, paused, refused, restarts>>]_vars
Completion == <>[]live.done
====
