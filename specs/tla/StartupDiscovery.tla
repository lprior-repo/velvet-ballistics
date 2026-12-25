---- MODULE StartupDiscovery ----
\* Startup discovery over one snapshot. Each run is one of five row shapes:
\*   "H" header only (never admitted), "A" accept event only (never admitted),
\*   "L" live: header plus accept and admission, "F" finished: live plus a terminal event,
\*   "E" live without a header (event rows only).
\* Rule "old" charges every row of every run and visits every run with a row.
\* Rule "new" charges only live rows, visits admitted runs, and refuses only when live rows
\* exceed MaxRows.
EXTENDS Naturals, FiniteSets, Sequences, TLC

CONSTANTS Runs, MaxRows, Rule

ASSUME /\ Runs = {1, 2, 3}
       /\ MaxRows \in Nat
       /\ Rule \in {"old", "new"}

VARIABLES kinds, phase, visited, refused, liveRows

vars == <<kinds, phase, visited, refused, liveRows>>

Kinds == {"H", "A", "L", "F", "E"}

Header(k) == IF k \in {"H", "L", "F"} THEN 1 ELSE 0
EventRows(k) == IF k = "H" THEN 0
                ELSE IF k = "A" THEN 1
                ELSE IF k = "F" THEN 3
                ELSE 2
Rows(k) == Header(k) + EventRows(k)
Admitted(k) == k \in {"L", "F", "E"}
Terminal(k) == k = "F"
Decision(k) == IF ~Admitted(k) THEN "Skip" ELSE IF Terminal(k) THEN "Finished" ELSE "Live"

RECURSIVE SumRows(_)
SumRows(S) == IF S = {} THEN 0
              ELSE LET x == CHOOSE y \in S : TRUE
                   IN Rows(kinds[x]) + SumRows(S \ {x})

LiveRuns == {r \in Runs : Decision(kinds[r]) = "Live"}
AdmittedRuns == {r \in Runs : Admitted(kinds[r])}
RowRuns == {r \in Runs : Rows(kinds[r]) > 0}

\* The rows the rule charges against its budget, and the runs it visits.
Charged == IF Rule = "new" THEN LiveRuns ELSE RowRuns
Visits == IF Rule = "new" THEN {r \in Runs : Decision(kinds[r]) # "Skip"} ELSE RowRuns
Refuse == SumRows(Charged) > MaxRows

Outcome == IF Refuse THEN {} ELSE Visits
Bit(r) == IF r \in Outcome THEN "1" ELSE "0"
KindStr == kinds[1] \o kinds[2] \o kinds[3]

Init == /\ kinds \in [Runs -> Kinds]
        /\ phase = "scan"
        /\ visited = {}
        /\ refused = FALSE
        /\ liveRows = 0

Decide == /\ phase = "scan"
          /\ phase' = "done"
          /\ refused' = Refuse
          /\ liveRows' = SumRows(Charged)
          /\ visited' = Outcome
          /\ UNCHANGED kinds
          /\ PrintT("VBROW:" \o KindStr \o "|" \o ToString(MaxRows) \o "|"
                    \o Bit(1) \o Bit(2) \o Bit(3) \o "|"
                    \o IF Refuse THEN "R" ELSE "K")

Next == Decide \/ (phase = "done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Decide)

TypeOK == /\ kinds \in [Runs -> Kinds]
          /\ phase \in {"scan", "done"}
          /\ visited \subseteq Runs
          /\ refused \in BOOLEAN
          /\ liveRows \in Nat

\* A refusal means the live rows alone exceed the bound. Finished or never-admitted rows never
\* cause it.
RefusalImpliesLiveOverflow == (phase = "done" /\ refused) =>
                                SumRows(LiveRuns) > MaxRows

\* Only admitted runs are visited.
VisitedAreAdmitted == phase = "done" => visited \subseteq AdmittedRuns

\* Without a refusal, every admitted run is visited, finished ones included.
CompleteWhenAccepted == (phase = "done" /\ ~refused) => visited = AdmittedRuns

Progress == <>(phase = "done")
====
