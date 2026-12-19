---- MODULE JournalDecode ----
EXTENDS Naturals, Sequences, TLC

Fault == <<"Short", "Magic", "Old", "Future", "Unknown", "Family", "Length",
           "Limit", "Crc", "Continuation", "Cut", "Extra", "Digest", "Wire",
           "Parity", "Remainder", "Invalid", "Sequence", "Clean">>
Fields == {{3,4}, {5,6,10,15}, {11,12}, {14,16,17}}
Inputs == {p \in (DOMAIN Fault) \X (DOMAIN Fault) :
           /\ p[1] <= p[2]
           /\ (p[2] = 19 => p[1] = 19)
           /\ \A field \in Fields : p[1] # p[2] => ~(p[1] \in field /\ p[2] \in field)}

VARIABLES pair, stage, outcome
vars == <<pair, stage, outcome>>
First(lo,hi) == IF pair[1] \in lo..hi THEN Fault[pair[1]]
                ELSE IF pair[2] \in lo..hi THEN Fault[pair[2]] ELSE "Ok"
Init == /\ pair \in Inputs /\ stage = "Header" /\ outcome = "Pending"
Check(s, result, next) ==
    /\ stage = s /\ UNCHANGED pair
    /\ stage' = IF result = "Ok" THEN next ELSE "Done"
    /\ outcome' = IF stage' = "Done" THEN result ELSE "Pending"
    /\ PrintT("VBROW:" \o Fault[pair[1]] \o "|" \o Fault[pair[2]] \o "|" \o s \o "|" \o result \o "|" \o stage')
Header == Check("Header", First(1,9), "Kind")
Kind == Check("Kind", First(10,10), "Payload")
Payload == Check("Payload", First(11,13), "Record")
Record == Check("Record", First(14,17), "Event")
Event == Check("Event", First(18,18), "Done")
Advance == Header \/ Kind \/ Payload \/ Record \/ Event
Next == Advance \/ (stage = "Done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)
Integrity == /\ (stage \in {"Kind", "Payload", "Record", "Event"} => pair[1] > 9)
             /\ (stage \in {"Record", "Event"} => pair[1] > 13)
             /\ (stage = "Event" => pair[1] > 17)
             /\ (stage = "Done" => outcome = IF pair[1] = 19 THEN "Ok" ELSE Fault[pair[1]])
Progress == <> (stage = "Done")
====
