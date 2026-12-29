---- MODULE DroppedCommand ----
EXTENDS Naturals, Sequences, TLC

\* A = (7, None, unavailable), B = (9, Some(43), expired).
\* P is an ordinary submission for 7. T consumes only the latest notice.
VARIABLES path, actions, depth, takes, latest, count, lost, pending, history
vars == <<path, actions, depth, takes, latest, count, lost, pending, history>>
Init == /\ path = "" /\ actions = <<>> /\ depth = 0 /\ takes = "" /\ latest = "-"
        /\ count = 0 /\ lost = 0 /\ pending = <<>> /\ history = <<>>

Push(a) == /\ pending' = IF Len(pending) = 2 THEN pending ELSE Append(pending,a)
           /\ lost' = lost + (IF Len(pending) = 2 THEN 1 ELSE 0)
           /\ history' = Append(IF Len(history) = 2 THEN Tail(history) ELSE history,a)
Record(a) == /\ a \in {"A","B"} /\ Push(a)
             /\ count' = count + 1 /\ latest' = a \o ToString(count')
             /\ UNCHANGED takes
Take == /\ takes' = takes \o latest \o "," /\ latest' = "-"
        /\ UNCHANGED <<count,lost,pending,history>>
Step(a) == /\ depth < 4 /\ depth' = depth + 1 /\ path' = path \o a
           /\ actions' = Append(actions,a)
           /\ \/ Record(a)
              \/ (a = "T" /\ Take)
              \/ (a = "P" /\ Push(a) /\ UNCHANGED <<count,latest,takes>>)
Codes(s) == CASE Len(s) = 0 -> "" [] Len(s) = 1 -> s[1] [] OTHER -> s[1] \o s[2]
Done == /\ depth = 4 /\ UNCHANGED vars
        /\ PrintT("VBROW:" \o path \o "|" \o takes \o "|" \o latest \o "|"
                  \o ToString(count) \o "|" \o ToString(lost) \o "|"
                  \o Codes(pending) \o "|" \o Codes(history))
Next == Done \/ (\E a \in {"A","B","P","T"}: Step(a))
Bounded == /\ Len(history) = Len(pending) /\ Len(pending) <= 2
           /\ count <= Len(pending) + lost /\ Len(pending) + lost <= depth
\* Independent prefix oracle: remove takes for the two event windows,
\* remove ordinary pushes for the most recent notice or consumption.
Events == SelectSeq(actions,LAMBDA a: a # "T")
Notices == SelectSeq(actions,LAMBDA a: a # "P")
Last == IF Notices = <<>> THEN "T" ELSE Notices[Len(Notices)]
Identity == /\ count = Len(SelectSeq(Events,LAMBDA a: a # "P"))
            /\ latest = IF Last = "T" THEN "-" ELSE Last \o ToString(count)
Windows == /\ lost + Len(pending) = Len(Events)
           /\ pending = SubSeq(Events,1,IF Len(Events) < 2 THEN Len(Events) ELSE 2)
           /\ history = SubSeq(Events,lost+1,Len(Events))
====
