---- MODULE StartupDiscovery ----
\* Startup reads every stored run once and says what its own rows say. Each run has one shape:
\*   "H" header only, "A" accepted only: never admitted,
\*   "L" live: header, accept and admission, "E" the same without a header,
\*   "N" failed, checkpointed and retried by an operator: live again,
\*   "B" live with more rows than one run may have,
\*   "F" finished, "G" finished with more rows than one run may have,
\*   "R" failed, keeping its retry checkpoint: over, although the last row ends nothing,
\*   "D" live with one row that does not decode, "X" the same and then finished.
\* The last rows of a run are read first. The rest of a run that is over is not read, so its
\* damage is not seen and names nothing.
\* badKey is a row whose key names no run. It is the first row of its keyspace.
\* Rule "old" reads everything first. It stops at a damaged row, and when the live rows of all
\* runs together exceed the limit. Rule "new" judges one run at a time.
EXTENDS Naturals, Sequences, TLC

CONSTANTS MaxRows, Rule

Runs == {1, 2}
Kinds == {"H", "A", "L", "E", "N", "B", "F", "G", "R", "D", "X"}

VARIABLES kinds, badKey, at, report, end
vars == <<kinds, badKey, at, report, end>>

Rows(k) == CASE k \in {"H", "A"} -> 1
             [] k = "E" -> 2
             [] k \in {"L", "D"} -> 3
             [] k \in {"F", "X"} -> 4
             [] k = "R" -> 5
             [] k = "N" -> 6
             [] k = "B" -> 7
             [] k \in {"G", "T", "C"} -> 8
Intact(k) == k \notin {"D", "X"}
Admitted(k) == k \notin {"H", "A"}
\* StartupRetryTail supplies the two additional bounded attempt pairs.
FinishAttempt(k) == IF k = "T" THEN 1 ELSE 2
Over(k) == k \in {"F", "G", "R", "X"} \/ (k \in {"T", "C"} /\ FinishAttempt(k) >= 2)

Verdict(k) == IF Over(k) THEN "O"
              ELSE IF ~Intact(k) THEN "D"
              ELSE IF Rows(k) > MaxRows THEN "B"
              ELSE IF Admitted(k) THEN "L" ELSE "N"

Charge(k) == IF Admitted(k) /\ ~Over(k) THEN Rows(k) ELSE 0
OldPreflightFails == \/ \E r \in Runs : ~Intact(kinds[r])
                     \/ Charge(kinds[1]) + Charge(kinds[2]) > MaxRows

Init == /\ kinds \in [Runs -> Kinds]
        /\ badKey \in BOOLEAN
        /\ at = 1
        /\ report = [r \in Runs |-> "-"]
        /\ end = "-"

Row(last) == PrintT("VBROW:" \o kinds[1] \o kinds[2] \o "|" \o (IF badKey THEN "1" ELSE "0")
                    \o "|" \o report[1] \o report[2] \o "|" \o last)

Stop == /\ end = "-" /\ at = 1
        /\ badKey \/ (Rule = "old" /\ OldPreflightFails)
        /\ end' = "S"
        /\ Row("S")
        /\ UNCHANGED <<kinds, badKey, at, report>>

Read == /\ end = "-" /\ at \in Runs
        /\ ~badKey /\ ~(Rule = "old" /\ OldPreflightFails)
        /\ report' = [report EXCEPT ![at] = Verdict(kinds[at])]
        /\ at' = at + 1
        /\ UNCHANGED <<kinds, badKey, end>>

Finish == /\ end = "-" /\ at = 3
          /\ end' = "K"
          /\ Row("K")
          /\ UNCHANGED <<kinds, badKey, at, report>>

Work == Stop \/ Read \/ Finish
Next == Work \/ (end # "-" /\ UNCHANGED vars)
\* Scan phases are exclusive. Each enabled phase must make progress;
\* no fairness is assumed of the input histories or of an operator.
ScanFairness == WF_vars(Stop) /\ WF_vars(Read) /\ WF_vars(Finish)
Spec == Init /\ [][Next]_vars /\ ScanFairness

TypeOK == /\ kinds \in [Runs -> Kinds]
          /\ badKey \in BOOLEAN
          /\ at \in 1..3
          /\ report \in [Runs -> {"-", "D", "O", "B", "N", "L"}]
          /\ end \in {"-", "K", "S"}

\* The shapes that a server has to pick up again, listed by name.
Healthy == {"L", "E", "N"}

\* A healthy run is never refused because of another run, whatever that one is.
HealthyRunsAreServed == (end # "-" /\ ~badKey) =>
    \A r \in Runs : kinds[r] \in Healthy => report[r] = "L"

\* The scan ends early only for a cause that names no run.
StopNamesNoRun == end = "S" => badKey

\* Every other run is reported too, and for what is wrong with itself.
EveryRunIsNamed == end = "K" => \A r \in Runs :
    /\ (report[r] = "D") = (kinds[r] = "D")
    /\ (report[r] = "O") = (kinds[r] \in {"F", "G", "R", "X"})
    /\ (report[r] = "B") = (kinds[r] = "B")
    /\ (report[r] = "N") = (kinds[r] \in {"H", "A"})

Progress == <>(end # "-")
====
