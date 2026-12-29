---- MODULE IpcHeader ----
EXTENDS Naturals, Sequences, TLC

Tags == {1,2,3,4,5,6,7,8,9,10,11,18,19,20,21,22,65535}
Command(t) == CASE t = 1 -> "SubmitRun" [] t = 2 -> "SubmitRunInline"
                [] t = 3 -> "CancelRun" [] t = 4 -> "InspectRun"
                [] t = 5 -> "ListEvents" [] t = 6 -> "AnswerAsk"
                [] t = 7 -> "CompleteAction" [] t = 8 -> "FailAction"
                [] t = 9 -> "DrainTrace" [] t = 10 -> "Health"
                [] t = 11 -> "Shutdown" [] t = 18 -> "SubmitBoundGateDecision"
                [] t = 19 -> "InspectPendingAsk" [] t = 20 -> "ListSetAside"
                [] t = 21 -> "CommandOutcome" [] t = 22 -> "ListEventsWithStats"
                [] OTHER -> "UnknownCommand"
Mask(t) == CASE t \in {1,2,5} -> 255 [] t = 4 -> 3 [] t = 9 -> 7 [] OTHER -> 0
Inputs == {<<t, 0, f>> : t \in Tags, f \in {0,1,3,4,7,8,255,256,65535}}
          \cup {<<4, defects, f>> : defects \in 1..15, f \in {3,4,65535}}
VARIABLES request, result
vars == <<request, result>>
tag == request[1]
faults == request[2]
flags == request[3]
Invalid(bit) == (faults \div bit) % 2 = 1
Decision == IF Invalid(1) THEN "Magic" ELSE IF Invalid(2) THEN "Version"
            ELSE IF Invalid(4) THEN "Reserved" ELSE IF Invalid(8) THEN "Length"
            ELSE IF flags >= 256 THEN "ReservedFlags"
            ELSE IF flags > Mask(tag) THEN "Flags" ELSE "Deliver"
Init == /\ request \in Inputs /\ result = "Unread"
Decode == /\ result = "Unread" /\ UNCHANGED request /\ result' = Decision
          /\ PrintT("VBROW:" \o Command(tag) \o "|" \o ToString(tag) \o "|" \o ToString(Mask(tag))
                    \o "|" \o ToString(faults) \o "|" \o ToString(flags) \o "|" \o result')
Next == Decode \/ (result # "Unread" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Decode)
Safe == /\ request \in Inputs
        /\ result \in {"Unread", "Magic", "Version", "Reserved", "Length", "ReservedFlags", "Flags", "Deliver"}
        /\ (result # "Unread" => ((result = "Deliver") = (faults = 0 /\ flags <= Mask(tag))))
        /\ (result \in {"ReservedFlags", "Flags"} => faults = 0)
        /\ (result = "Flags" => flags < 256)
        /\ (result = "Length" => faults = 8)
        /\ (result = "Reserved" => faults \in {4,12})
        /\ (result = "Version" => faults \in {2,6,10,14})
Progress == <> (result # "Unread")
====
