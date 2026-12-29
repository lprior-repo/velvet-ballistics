---- MODULE ReceiptRollback ----
EXTENDS Naturals, Sequences, TLC

\* The input is a cut of a journal, not necessarily a successful execution.
\* C writes a capture, S starts, F fails, H starts the handler, X starts
\* a different step, Q schedules, T times out, R resolves a timer.
CONSTANT KeepStale, TrustTimeout, KeepFailureOnVisit, KeepTimeoutOnVisit
VARIABLES kind, rows, capture, mark, failure, timeout, phase, visited
vars == <<kind, rows, capture, mark, failure, timeout, phase, visited>>

Wait == {<<"C","S","F","H","C">>, <<"C","S","F","X">>,
         <<"S","F","H">>, <<"C","S","Q","F","H">>,
         <<"C","S","Q","R","F","H">>, <<"C","S","F","H","S">>}
Ask == {<<"C","S","Q","T","S">>, <<"S","T">>, <<"S","Q","X","T">>,
        <<"S","Q","T","T">>, <<"S","Q","S","Q","T">>}
Paths == IF kind = "W" THEN Wait ELSE Ask
CanAppend(r) == \E path \in Paths : Len(r) <= Len(path) /\ SubSeq(path,1,Len(r)) = r
Init == /\ kind \in {"A","W"} /\ rows = <<>> /\ capture = 0 /\ mark = "None"
        /\ failure = 0 /\ timeout = 0 /\ phase = "idle" /\ visited = FALSE

AppendRow(e) ==
    LET pos == Len(rows)+1
        handled == kind = "W" /\ e = "H" /\ phase = "failed"
        expired == kind = "A" /\ e = "T" /\ (phase = "scheduled" \/ TrustTimeout)
    IN /\ UNCHANGED kind
       /\ CanAppend(Append(rows,e)) /\ rows' = Append(rows,e)
       /\ capture' = IF e = "C" THEN pos ELSE capture
       /\ visited' = (visited \/ e = "S")
       /\ phase' = CASE e = "S" /\ ~visited -> "started"
                     [] e = "Q" /\ phase = "started" -> "scheduled"
                     [] e = "F" /\ phase = "started" -> "failed"
                     [] OTHER -> "idle"
       /\ failure' = IF handled THEN pos-1 ELSE IF e = "S" /\ ~KeepFailureOnVisit THEN 0 ELSE failure
       /\ timeout' = IF expired THEN pos ELSE IF e = "S" /\ ~KeepTimeoutOnVisit THEN 0 ELSE timeout
       /\ mark' = CASE e = "S" -> "Running"
                    [] e = "Q" -> IF kind = "W" THEN "Waiting" ELSE "Asking"
                    [] e = "F" \/ expired -> "Failed"
                    [] e = "R" -> "Succeeded"
                    [] OTHER -> mark
Next == \E e \in {"C","S","F","H","X","Q","T","R"} : AppendRow(e)
Spec == Init /\ [][Next]_vars

Retained == IF KeepStale \/ capture >= failure THEN capture ELSE 0
NoStale == failure > 0 /\ capture < failure => Retained = 0
OnlyScheduled == timeout > 0 => timeout > 1 /\ rows[timeout-1] = "Q" /\ rows[timeout] = "T"
FailureOwned == failure > 0 => \A i \in (failure+1)..Len(rows) : rows[i] # "S"
TimeoutOwned == timeout > 0 => \A i \in (timeout+1)..Len(rows) : rows[i] # "S"
RECURSIVE Text(_)
Text(r) == IF r = <<>> THEN "" ELSE Head(r) \o Text(Tail(r))
Export == rows = <<>> \/ PrintT("VBROW:" \o kind \o Text(rows) \o "|" \o ToString(Retained)
            \o "|" \o mark \o "|" \o ToString(failure) \o "|" \o ToString(timeout))
====
