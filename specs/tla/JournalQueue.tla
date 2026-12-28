---- MODULE JournalQueue ----
EXTENDS Naturals, Sequences, TLC

\* The queue between the shards and the disk. Rows enter alone or as one atomic
\* group and leave in groups: a flush takes the first group whatever its size,
\* and further groups while the total stays within the batch. A refused commit
\* leaves the queue as it was. A stop closes the queue first, then flushes it dry.
\* A stop that does not sync the disk does the same to the queue.
\* A flush syncs the disk when it is a durable one or when it takes a strict row,
\* wherever in the batch that row is; one strict row a path is enough for that. A sync covers every row that was written
\* before. A durable stop syncs with the rows that it finds, so a stop of an empty
\* queue syncs nothing; the engine syncs the journal itself after it.
Capacity == 4
Batch == 2
Groups == [put |-> [rows |-> 1, strict |-> FALSE], sure |-> [rows |-> 1, strict |-> TRUE],
           pair |-> [rows |-> 2, strict |-> FALSE], triple |-> [rows |-> 3, strict |-> FALSE]]
Sends == 3
Services == 2

VARIABLES pending, disk, safe, accepted, closed, sent, served, path, reply
vars == <<pending, disk, safe, accepted, closed, sent, served, path, reply>>

RECURSIVE Sum(_)
Sum(groups) == IF groups = <<>> THEN 0 ELSE Head(groups).rows + Sum(Tail(groups))
Init == /\ pending = <<>> /\ disk = 0 /\ safe = 0 /\ accepted = <<>> /\ closed = FALSE
        /\ sent = 0 /\ served = 0 /\ path = "" /\ reply = "-"

Step(op) == /\ path' = (IF path = "" THEN op ELSE path \o "," \o op)
            /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o ToString(Sum(pending'))
                      \o "|" \o ToString(disk') \o "|"
                      \o (IF closed' THEN "closed" ELSE IF Sum(pending') = Capacity THEN "full" ELSE "open")
                      \o "|" \o ToString(Capacity - Sum(pending'))
                      \o "|" \o (IF safe' = disk' THEN "synced" ELSE "loose"))

Send(op) ==
    /\ sent < Sends /\ sent' = sent + 1 /\ (closed => op = "put" /\ reply # "Shutdown")
    /\ (Groups[op].strict => \A n \in DOMAIN accepted : ~accepted[n].strict)
    /\ IF closed THEN reply' = "Shutdown" /\ UNCHANGED <<pending, accepted>>
       ELSE IF Sum(pending) + Groups[op].rows > Capacity
       THEN reply' = "Full" /\ UNCHANGED <<pending, accepted>>
       ELSE /\ reply' = "Queued" /\ pending' = Append(pending, Groups[op])
            /\ accepted' = Append(accepted, Groups[op])
    /\ UNCHANGED <<disk, safe, closed, served>> /\ Step(op)

\* How many groups one flush takes.
Taken(queue) == IF Len(queue) > 1 /\ queue[1].rows + queue[2].rows <= Batch THEN 2 ELSE IF queue = <<>> THEN 0 ELSE 1
Syncs(batch, durable) == durable \/ \E i \in DOMAIN batch : batch[i].strict
Flush(op, durable) ==
    LET batch == SubSeq(pending, 1, Taken(pending)) IN
    /\ pending # <<>> /\ pending' = SubSeq(pending, Len(batch) + 1, Len(pending))
    /\ disk' = disk + Sum(batch) /\ safe' = (IF Syncs(batch, durable) THEN disk' ELSE safe)
    /\ reply' = "Wrote" /\ UNCHANGED closed /\ Step(op)
Refused == /\ pending # <<>> /\ reply # "Failed" /\ reply' = "Failed"
           /\ UNCHANGED <<pending, disk, safe, closed>> /\ Step("refuse")
\* What is safe when one flush after the other has emptied the queue.
RECURSIVE Dry(_, _, _, _)
Dry(queue, written, synced, durable) ==
    IF queue = <<>> THEN synced
    ELSE LET batch == SubSeq(queue, 1, Taken(queue))
             now == written + Sum(batch)
         IN Dry(SubSeq(queue, Len(batch) + 1, Len(queue)), now, IF Syncs(batch, durable) THEN now ELSE synced, durable)
Stop(op, durable) ==
    /\ (sent > 0 /\ (~closed \/ pending # <<>>)) /\ closed' = TRUE /\ pending' = <<>> /\ disk' = disk + Sum(pending)
    /\ safe' = Dry(pending, disk, safe, durable) /\ reply' = "Stopped" /\ Step(op)
RefusedStop == /\ pending # <<>> /\ closed' = TRUE /\ reply' = "Failed"
               /\ UNCHANGED <<pending, disk, safe>> /\ Step("refuse-stop")
Serve == /\ served < Services /\ served' = served + 1 /\ UNCHANGED <<sent, accepted>>
         /\ \/ Flush("flush", FALSE) \/ Flush("flush-durable", TRUE) \/ Refused
            \/ Stop("stop", TRUE) \/ Stop("stop-unsynced", FALSE) \/ RefusedStop
Next == Serve \/ \E op \in DOMAIN Groups : Send(op)
Spec == Init /\ [][Next]_vars

TypeOK == /\ closed \in BOOLEAN /\ sent \in 0..Sends /\ served \in 0..Services
          /\ Sum(pending) <= Capacity /\ safe \in 0..disk

\* Every accepted row is on disk or queued, once.
NothingLostOrDoubled == disk + Sum(pending) = Sum(accepted)
\* The disk ends between two groups, never inside one.
GroupsAreWhole == \E n \in 0..Len(accepted) : disk = Sum(SubSeq(accepted, 1, n))
\* A stop that reports success leaves nothing in the queue.
StoppedIsDry == reply = "Stopped" => pending = <<>>
\* A strict row that is on the disk outlives a power loss, and with it every row
\* in front of it.
StrictRowsAreSynced == \A n \in 1..Len(accepted) :
    accepted[n].strict /\ Sum(SubSeq(accepted, 1, n)) <= disk => Sum(SubSeq(accepted, 1, n)) <= safe
\* Nothing enters after the stop began.
ClosedStaysClosed == reply = "Queued" => ~closed
====
