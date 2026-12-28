---- MODULE JournalQueue ----
EXTENDS Naturals, Sequences, TLC

\* The queue between the shards and the disk. Rows enter alone or as one atomic
\* group and leave in groups: a flush takes the first group whatever its size,
\* and further groups while the total stays within the batch. A refused commit
\* leaves the queue as it was. A stop closes the queue first, then flushes it dry.
\* A stop that does not sync the disk does the same to the queue.
Capacity == 4
Batch == 2
Groups == [put |-> 1, pair |-> 2, triple |-> 3]
Sends == 3
Services == 2

VARIABLES pending, disk, accepted, closed, sent, served, path, reply
vars == <<pending, disk, accepted, closed, sent, served, path, reply>>

RECURSIVE Sum(_)
Sum(groups) == IF groups = <<>> THEN 0 ELSE Head(groups) + Sum(Tail(groups))
Init == /\ pending = <<>> /\ disk = 0 /\ accepted = <<>> /\ closed = FALSE
        /\ sent = 0 /\ served = 0 /\ path = "" /\ reply = "-"

Step(op) == /\ path' = (IF path = "" THEN op ELSE path \o "," \o op)
            /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o ToString(Sum(pending'))
                      \o "|" \o ToString(disk') \o "|"
                      \o (IF closed' THEN "closed" ELSE IF Sum(pending') = Capacity THEN "full" ELSE "open")
                      \o "|" \o ToString(Capacity - Sum(pending')))

Send(op) ==
    /\ sent < Sends /\ sent' = sent + 1 /\ (closed => op = "put" /\ reply # "Shutdown")
    /\ IF closed THEN reply' = "Shutdown" /\ UNCHANGED <<pending, accepted>>
       ELSE IF Sum(pending) + Groups[op] > Capacity
       THEN reply' = "Full" /\ UNCHANGED <<pending, accepted>>
       ELSE /\ reply' = "Queued" /\ pending' = Append(pending, Groups[op])
            /\ accepted' = Append(accepted, Groups[op])
    /\ UNCHANGED <<disk, closed, served>> /\ Step(op)

\* How many groups one flush takes.
Taken(queue) == IF Len(queue) > 1 /\ queue[1] + queue[2] <= Batch THEN 2 ELSE IF queue = <<>> THEN 0 ELSE 1
Flush == LET n == Taken(pending) IN
         /\ pending # <<>> /\ pending' = SubSeq(pending, n + 1, Len(pending))
         /\ disk' = disk + Sum(SubSeq(pending, 1, n))
         /\ reply' = "Wrote" /\ UNCHANGED closed /\ Step("flush")
Refused == /\ pending # <<>> /\ reply # "Failed" /\ reply' = "Failed" /\ UNCHANGED <<pending, disk, closed>> /\ Step("refuse")
Stop(op) == /\ (sent > 0 /\ (~closed \/ pending # <<>>)) /\ closed' = TRUE /\ pending' = <<>> /\ disk' = disk + Sum(pending)
        /\ reply' = "Stopped" /\ Step(op)
RefusedStop == /\ pending # <<>> /\ closed' = TRUE /\ reply' = "Failed"
               /\ UNCHANGED <<pending, disk>> /\ Step("refuse-stop")
Serve == /\ served < Services /\ served' = served + 1 /\ UNCHANGED <<sent, accepted>>
         /\ Flush \/ Refused \/ Stop("stop") \/ Stop("stop-unsynced") \/ RefusedStop
Next == Serve \/ \E op \in DOMAIN Groups : Send(op)
Spec == Init /\ [][Next]_vars

TypeOK == /\ closed \in BOOLEAN /\ sent \in 0..Sends /\ served \in 0..Services
          /\ Sum(pending) <= Capacity

\* Every accepted row is on disk or queued, once.
NothingLostOrDoubled == disk + Sum(pending) = Sum(accepted)
\* The disk ends between two groups, never inside one.
GroupsAreWhole == \E n \in 0..Len(accepted) : disk = Sum(SubSeq(accepted, 1, n))
\* A stop that reports success leaves nothing in the queue.
StoppedIsDry == reply = "Stopped" => pending = <<>>
\* Nothing enters after the stop began.
ClosedStaysClosed == reply = "Queued" => ~closed
====
