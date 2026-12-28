---- MODULE TerminalCommands ----
EXTENDS Naturals, Sequences, TLC

VARIABLES owner, history, replies
vars == <<owner, history, replies>>
Live == {"Action", "Timer"}
Full == {"ActionFull", "TimerFull"}
\* So many other runs are being worked on that this one cannot be taken out.
Crowded == {"ActionCrowded", "TimerCrowded"}
Choices == {"Cancel", "Kill"}
Init == /\ owner \in Live \cup Full \cup Crowded \cup {"Missing", "Foreign", "Terminal"}
        /\ history = <<>> /\ replies = 0

Rows(o,c) == CASE o = "Action" -> <<"Abandoned", c>>
               [] o = "Timer" -> <<c>>
               [] OTHER -> <<>>
Code(events) == CASE Len(events) = 2 -> events[1] \o "," \o events[2]
                  [] Len(events) = 1 -> events[1]
                  [] OTHER -> "-"
Stop(c,io) ==
    /\ replies < 2
    /\ (IF owner \in Live THEN io \in {"Commit", "Refuse"} ELSE io = "NoIO")
    /\ LET commit == io = "Commit"
           offered == Rows(owner, c)
           written == IF commit THEN offered ELSE <<>>
           result == CASE owner = "Missing" -> "NotFound"
                       [] owner = "Foreign" -> "WrongTicket"
                       [] owner \in Full -> "EncodeFailed"
                       [] owner \in Crowded -> "Crowded"
                       [] io = "Refuse" -> "JournalError"
                       [] OTHER -> "Ok"
       IN /\ owner' = IF commit THEN "Terminal" ELSE owner
          /\ history' = history \o written
          /\ replies' = replies + 1
          /\ PrintT("VBROW:" \o owner \o "|" \o c \o "|" \o io \o "|" \o result
                     \o "|" \o Code(offered) \o "|" \o Code(written) \o "|" \o owner'
                     \o "|" \o (IF commit THEN c ELSE "-"))
Service == \E c \in Choices, io \in {"Commit", "Refuse", "NoIO"} : Stop(c, io)
Next == Service \/ (replies = 2 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
OneWinner == /\ replies \in 0..2
             /\ history \in {<<>>, <<"Cancel">>, <<"Kill">>,
                             <<"Abandoned", "Cancel">>, <<"Abandoned", "Kill">>}
             /\ (history # <<>> => owner = "Terminal")
Publication == [][IF owner' # owner THEN
                       /\ owner \in Live /\ owner' = "Terminal"
                       /\ Len(history') = (IF owner = "Action" THEN 2 ELSE 1)
                    ELSE UNCHANGED history]_vars
Drain == <> (replies = 2)
====
