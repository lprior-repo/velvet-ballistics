---- MODULE TerminalCommands ----
EXTENDS Naturals, Sequences, TLC

\* A run is stopped by an operator, twice, and the server can die in between. What a stop
\* wrote is behind a sync, so the journal of the next server has it (`history` is on the
\* disk). A run that was stopped is not taken in again, and one whose stop was refused
\* stands where it stood.
VARIABLES owner, history, replies, restarted
vars == <<owner, history, replies, restarted>>
Live == {"Action", "Timer"}
Full == {"ActionFull", "TimerFull"}
\* So many other runs are being worked on that this one cannot be taken out.
Crowded == {"ActionCrowded", "TimerCrowded"}
Choices == {"Cancel", "Kill"}
Init == /\ owner \in Live \cup Full \cup Crowded \cup {"Missing", "Foreign", "Terminal"}
        /\ history = <<>> /\ replies = 0 /\ restarted = FALSE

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
          /\ replies' = replies + 1 /\ UNCHANGED restarted
          /\ PrintT("VBROW:" \o owner \o "|" \o c \o "|" \o io \o "|" \o result
                     \o "|" \o Code(offered) \o "|" \o Code(written) \o "|" \o owner'
                     \o "|" \o (IF commit THEN c ELSE "-"))
Service == \E c \in Choices, io \in {"Commit", "Refuse", "NoIO"} : Stop(c, io)
\* The next server knows nothing but the journal.
Restart == /\ ~restarted /\ replies = 1 /\ (owner \in Live \/ history # <<>>)
           /\ restarted' = TRUE /\ UNCHANGED <<history, replies>>
           /\ owner' = (IF history = <<>> THEN owner ELSE "Missing")
           /\ PrintT("VBROW:" \o owner \o "|Restart|NoIO|" \o (IF history = <<>> THEN "Recovered" ELSE "Over")
                     \o "|-|-|" \o owner' \o "|-")
Next == Service \/ Restart \/ (replies = 2 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
OneWinner == /\ replies \in 0..2
             /\ history \in {<<>>, <<"Cancel">>, <<"Kill">>,
                             <<"Abandoned", "Cancel">>, <<"Abandoned", "Kill">>}
             /\ (history # <<>> => owner = "Terminal" \/ restarted)
\* However the server goes on, nobody works on a run after its stop was answered.
StoppedStaysStopped == history # <<>> => owner \notin Live
Publication == [][IF restarted' # restarted THEN UNCHANGED history
                    ELSE IF owner' # owner THEN
                       /\ owner \in Live /\ owner' = "Terminal"
                       /\ Len(history') = (IF owner = "Action" THEN 2 ELSE 1)
                    ELSE UNCHANGED history]_vars
Drain == <> (replies = 2)
====
