---- MODULE AdmissionPrefix ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* The rows after RunAccepted and the admission row, as two readers judge them:
\* owned activation, before it starts the run, and recovery, after a restart.
\* C compatibility decision, T tenant, O lifetime origin, S the first step.
\* c is a C whose sequence number skips one, t is a T that names another run.
\* A submission writes C, then T, then O; each row is there or not.
Kinds == {"C", "T", "O", "S", "c", "t"}
Shapes == {"budget", "plain"}

VARIABLES shape, rows
vars == <<shape, rows>>

\* A reader keeps what it has seen: which rows, whether the origin is known,
\* whether the run has started, and whether it has given up.
Start == [seen |-> {}, origin |-> FALSE, begun |-> FALSE, ok |-> TRUE]
Refuse(r) == [r EXCEPT !.ok = FALSE]
Common(r, kind) ==
    IF kind \in {"c", "t"} \/ kind \in r.seen \/ r.origin THEN Refuse(r)
    ELSE IF kind = "O" THEN IF shape = "plain" THEN Refuse(r) ELSE [r EXCEPT !.origin = TRUE]
    ELSE [r EXCEPT !.seen = @ \cup {kind}]
\* An owned run has not started, so activation refuses a step.
Activate(r, kind) == IF ~r.ok \/ kind = "S" THEN Refuse(r) ELSE Common(r, kind)
\* Recovery reads on into the history, where no admission row may follow.
Recover(r, kind) == IF ~r.ok THEN r
                    ELSE IF kind = "S" THEN [r EXCEPT !.begun = TRUE]
                    ELSE IF r.begun THEN Refuse(r) ELSE Common(r, kind)
RECURSIVE Fold(_, _, _)
Fold(Reader(_, _), r, tail) == IF tail = <<>> THEN r ELSE Fold(Reader, Reader(r, Head(tail)), Tail(tail))
Done(r) == r.ok /\ (shape = "budget" => r.origin)
\* An owned run always carries its compatibility decision.
Activated == LET r == Fold(Activate, Start, rows) IN Done(r) /\ "C" \in r.seen
Recovered == Done(Fold(Recover, Start, rows))

RECURSIVE Text(_)
Text(tail) == IF tail = <<>> THEN "" ELSE Head(tail) \o Text(Tail(tail))
Bit(b) == IF b THEN "1" ELSE "0"
Emit == PrintT("VBROW:" \o shape \o "|" \o Text(rows') \o "|" \o Bit(Activated') \o Bit(Recovered'))

Init == /\ shape \in Shapes /\ rows = <<>>
        /\ PrintT("VBROW:" \o shape \o "||" \o Bit(Activated) \o Bit(Recovered))
\* Every tail up to three rows, and the longest healthy one with one row more.
Append1 == \E kind \in Kinds :
              /\ Len(rows) < 3 \/ rows = <<"C", "T", "O">>
              /\ rows' = Append(rows, kind) /\ UNCHANGED shape /\ Emit
Next == Append1 \/ (~ENABLED Append1 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

TypeOK == shape \in Shapes /\ rows \in Seq(Kinds) /\ Len(rows) <= 4

\* What a submission can write, listed.
Written == {<<>>, <<"C">>, <<"T">>, <<"C", "T">>}
Submitted == {IF shape = "budget" THEN Append(head, "O") ELSE head : head \in Written}
WhatIsWrittenIsRead == rows \in Submitted => Recovered /\ (rows # <<>> /\ Head(rows) = "C" => Activated)
\* A run that activation starts can be recovered later.
ActivatedRunsRecover == Activated => Recovered
\* Nobody accepts a doubled, foreign or misplaced row.
Times(kind) == Cardinality({i \in DOMAIN rows : rows[i] = kind})
NoDoubtfulRow == Activated \/ Recovered =>
    /\ \A kind \in {"C", "T", "O"} : Times(kind) <= 1
    /\ Times("c") = 0 /\ Times("t") = 0
    /\ \A i, j \in DOMAIN rows : rows[i] \in {"O", "S"} /\ rows[j] \in {"C", "T"} => j < i
====
