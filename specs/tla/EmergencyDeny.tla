---- MODULE EmergencyDeny ----
EXTENDS Naturals, Sequences, TLC

\* May the action a run waits for be dispatched? A server allows it under a live
\* rule for that action, set since the server started. "stopall" on the server and
\* "operator" from outside latch a deny of every action in the journal. Each
\* question is answered with a decision row before anything is dispatched.
Settings == {"allow", "other", "stopall", "operator", "restart"}
Questions == {"ask", "secret", "unpinned"}

VARIABLES rule, latch, rows, log, reply
vars == <<rule, latch, rows, log, reply>>

Init == rule = "none" /\ latch = FALSE /\ rows = 0 /\ log = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Step(op) == /\ log' = Append(log, op)
            /\ PrintT("VBROW:" \o Text(log') \o "|" \o reply' \o "|"
                      \o (IF latch' THEN "1" ELSE "0") \o "|" \o ToString(rows'))
Said(op) == \E i \in DOMAIN log : log[i] = op

Set(op) == /\ ~Said(op) /\ Len(log) < 3 /\ reply' = "-" /\ UNCHANGED rows
           /\ rule' = CASE op \in {"allow", "other"} -> op [] op = "restart" -> "none" [] OTHER -> rule
           /\ latch' = (latch \/ op \in {"stopall", "operator"})
           /\ Step(op)
Answer(question) == IF latch THEN "DeniedEmergency"
                    ELSE IF question = "unpinned" THEN "DeniedAdmission"
                    ELSE IF question = "secret" \/ rule # "allow" THEN "DeniedLive"
                    ELSE "Allowed"
Ask(question) == /\ rows < 2 /\ log # <<>> /\ reply = "-"
                 /\ (question # "ask" => rows = 1 \/ Len(log) = 1)
                 /\ reply' = Answer(question) /\ rows' = rows + 1
                 /\ UNCHANGED <<rule, latch>> /\ Step(question)
Next == \/ \E op \in Settings : Set(op)
        \/ \E question \in Questions : Ask(question)
Spec == Init /\ [][Next]_vars

TypeOK == rule \in {"none", "allow", "other"} /\ latch \in BOOLEAN /\ rows \in 0..2

\* Read off what was said to the servers, not off their state.
Last == log[Len(log)]
AllowedIsEarned == reply = "Allowed" =>
    /\ Last = "ask"
    /\ \E i \in DOMAIN log : log[i] = "allow" /\ \A j \in i..Len(log) : log[j] \notin {"other", "restart"}
    /\ ~Said("stopall") /\ ~Said("operator")
EveryAnswerIsARow == rows = Len(SelectSeq(log, LAMBDA op : op \in Questions))
\* Whoever stopped all actions, and whatever came later, the latch is there.
LatchHolds == Said("stopall") \/ Said("operator") => latch
====
