---- MODULE HydrationAccounting ----
EXTENDS Naturals, Sequences, TLC
\* Every prefix starts from an empty frame with an admitted capacity. Ticket
\* and Legacy use distinct actions. Wrong* keeps Ticket's key but changes its
\* fencing token. Other is a fresh ticket. A refusal stops the batch.
VARIABLES limit, first, second, status, executed, live, evidence
vars == <<limit, first, second, status, executed, live, evidence>>
Starts == {"Ticket", "Legacy", "Complete", "Done", "Fail"}
TicketNext == {"Ticket", "WrongSchedule", "Other", "Legacy", "Complete", "WrongComplete"}
LegacyNext == {"Legacy", "Ticket", "Done", "Fail", "Complete"}
Schedules == {"Ticket", "Other", "Legacy"}
Options == CASE first = "-" -> Starts
             [] status # "Ok" \/ second # "-" -> {}
             [] first = "Ticket" -> TicketNext
             [] OTHER -> LegacyNext
Init == /\ limit \in 0..2 /\ first = "-" /\ second = "-" /\ status = "Ok"
        /\ executed = 0 /\ live = 0 /\ evidence = "None"
Duplicate(a) == a = "Ticket" /\ evidence = "Held"
Verdict(a) == CASE Duplicate(a) -> "Ok"
                [] a = "WrongSchedule" -> "Divergent"
                [] a = "WrongComplete" -> "Mismatch"
                [] a = "Complete" /\ evidence # "Held" -> "Missing"
                [] a \in Schedules /\ ~Duplicate(a) /\ live >= limit -> "Full"
                [] a \in {"Done", "Fail"} /\ live = 0 -> "Empty"
                [] OTHER -> "Ok"
Advance(a) ==
    /\ UNCHANGED limit
    /\ first' = IF first = "-" THEN a ELSE first
    /\ second' = IF first = "-" THEN "-" ELSE a
    /\ status' = Verdict(a)
    /\ IF status' # "Ok" \/ Duplicate(a)
       THEN UNCHANGED <<executed, live, evidence>>
       ELSE /\ executed' = executed + 1
            /\ live' = IF a \in Schedules THEN live + 1 ELSE live - 1
            /\ evidence' = CASE a = "Ticket" -> "Held"
                             [] a = "Complete" -> "Done"
                             [] OTHER -> evidence
    /\ PrintT("VBROW:" \o ToString(limit) \o "|" \o first' \o "|" \o second' \o "|"
              \o status' \o "|" \o ToString(executed') \o "|" \o ToString(live') \o "|" \o evidence')
Next == (\E a \in Options : Advance(a)) \/ (Options = {} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ limit \in 0..2 /\ live \in 0..limit /\ executed \in 0..2
          /\ evidence \in {"None", "Held", "Done"}
          /\ status \in {"Ok", "Empty", "Missing", "Mismatch", "Divergent", "Full"}
Observed == <<status, executed, live, evidence>>
InitialRows == second = "-" => Observed = CASE first = "-" -> <<"Ok",0,0,"None">>
    [] first = "Complete" -> <<"Missing",0,0,"None">>
    [] first \in {"Done", "Fail"} -> <<"Empty",0,0,"None">>
    [] OTHER -> IF limit = 0 THEN <<"Full",0,0,"None">>
                ELSE <<"Ok",1,1,IF first = "Ticket" THEN "Held" ELSE "None">>
DuplicateFree == first = "Ticket" /\ second = "Ticket" => Observed = <<"Ok",1,1,"Held">>
TicketIdentity == /\ second = "WrongSchedule" => Observed = <<"Divergent",1,1,"Held">>
                  /\ second = "WrongComplete" => Observed = <<"Mismatch",1,1,"Held">>
                  /\ first = "Legacy" /\ second = "Complete" => Observed = <<"Missing",1,1,"None">>
Capacity == second \in Schedules /\ ~(first = "Ticket" /\ second = "Ticket") =>
    IF limit = 1 THEN Observed = <<"Full",1,1,IF first = "Ticket" THEN "Held" ELSE "None">>
    ELSE Observed = <<"Ok",2,2,IF first = "Legacy" /\ second = "Legacy" THEN "None" ELSE "Held">>
Settled == /\ first = "Ticket" /\ second = "Complete" => Observed = <<"Ok",2,0,"Done">>
           /\ second \in {"Done", "Fail"} => Observed = <<"Ok",2,0,"None">>
====
