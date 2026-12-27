---- MODULE WriterLease ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* Leases that let one writer at a time append for a run, on a table of two.
\* A holder gives its lease back or drops it. One that no longer knows whether
\* its commit reached the disk puts the run in doubt: nobody may write for that
\* run again in this process, whatever becomes of the lease.
Runs == 1..3
Capacity == 2
MaxLen == 4

VARIABLES holder, doubt, seated, issued, log, reply
vars == <<holder, doubt, seated, issued, log, reply>>

\* holder: generation of the live lease, or 0. seated: runs with a table entry.
Init == /\ holder = [r \in Runs |-> 0] /\ doubt = {} /\ seated = {}
        /\ issued = 0 /\ log = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Shown(r) == IF holder'[r] = 0 THEN "-" ELSE ToString(holder'[r]) \o (IF r \in doubt' THEN "q" ELSE "ok")
Step(op) == /\ Len(log) < MaxLen /\ log' = Append(log, op)
            /\ PrintT("VBROW:" \o Text(log') \o "|" \o reply' \o "|"
                      \o Shown(1) \o " " \o Shown(2) \o " " \o Shown(3))
Name(op, r) == op \o ToString(r)

Take(r) == /\ reply' = (IF r \in seated THEN IF r \in doubt THEN "Quarantined" ELSE "Busy"
                        ELSE IF Cardinality(seated) = Capacity THEN "Full" ELSE "Ok")
           /\ IF reply' = "Ok"
              THEN /\ issued' = issued + 1 /\ holder' = [holder EXCEPT ![r] = issued + 1]
                   /\ seated' = seated \cup {r}
              ELSE UNCHANGED <<holder, seated, issued>>
           /\ UNCHANGED doubt /\ Step(Name("take", r))
\* The lease is gone either way; the entry of a run in doubt stays.
Return(op, r) == /\ holder[r] # 0 /\ holder' = [holder EXCEPT ![r] = 0]
                 /\ seated' = (IF r \in doubt THEN seated ELSE seated \ {r})
                 /\ reply' = (IF op = "drop" THEN "-" ELSE IF r \in doubt THEN "Quarantined" ELSE "Ok")
                 /\ UNCHANGED <<doubt, issued>> /\ Step(Name(op, r))
Doubt(r) == /\ holder[r] # 0 /\ doubt' = doubt \cup {r} /\ reply' = "Ok"
            /\ UNCHANGED <<holder, seated, issued>> /\ Step(Name("doubt", r))
Next == \/ \E r \in Runs : Take(r)
        \/ \E op \in {"free", "drop"} : Return(op, 1)
        \/ Return("free", 2) \/ Doubt(1)
Spec == Init /\ [][Next]_vars

TypeOK == /\ holder \in [Runs -> 0..MaxLen] /\ doubt \subseteq Runs
          /\ seated \subseteq Runs /\ issued \in 0..MaxLen

Positions(op) == {i \in DOMAIN log : log[i] = op}
\* Read off the log: a lease granted after a doubt about the same run would let
\* two writers append.
NoWriterAfterDoubt ==
    reply = "Ok" /\ log # <<>> /\ log[Len(log)] = "take1" => Positions("doubt1") = {}
\* A new lease never carries the number of an older one.
GenerationsRise == \A r, s \in Runs : r # s /\ holder[r] # 0 => holder[r] # holder[s]
FreshIsHighest == \A r \in Runs : reply = "Ok" /\ log[Len(log)] = Name("take", r) =>
    \A s \in Runs \ {r} : holder[s] < holder[r]
WithinTable == Cardinality({r \in Runs : holder[r] # 0}) <= Capacity
====
