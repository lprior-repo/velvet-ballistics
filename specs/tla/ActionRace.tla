---- MODULE ActionRace ----
EXTENDS Naturals, Sequences, TLC
VARIABLES first, delay, now, sent, queue, owner, durable
vars == <<first, delay, now, sent, queue, owner, durable>>
Commands == {"Cancel", "Complete"}
Second == IF first = "Cancel" THEN "Complete" ELSE "Cancel"
Last == IF delay = 3 THEN 4 ELSE 2
Init == /\ first \in Commands /\ delay \in {0,1,3} /\ now = 0 /\ sent = 0
        /\ queue = <<>> /\ owner = "Pending" /\ durable = "-"
Journal(c) == IF c = "Cancel" THEN "Abandon,Cancel" ELSE "Complete,Start,Succeed,Finish"
Trace(c) == IF c = "Cancel" THEN "Cancel" ELSE "Write,Complete,Start,Finish"
State == owner \o ":" \o ToString(Len(queue))
Emit(rank, ordinal, op, result, events, trace) ==
    PrintT("VBROW:" \o first \o "|" \o ToString(delay) \o "|" \o ToString(now + sent)
        \o "|" \o ToString(now) \o "|" \o ToString(rank) \o "|" \o ToString(ordinal)
        \o "|" \o op \o "|" \o State \o "|" \o State' \o "|" \o result
        \o "|" \o events \o "|" \o trace)
\* Completion requires a live ticket at ingress. A queued cancel does not
\* retire it until Tick. A late cancel is still queued as an idempotent command.
Deliver == /\ IF sent = 0 THEN TRUE ELSE sent = 1 /\ now = delay
           /\ LET cmd == IF sent = 0 THEN first ELSE Second
                  stale == cmd = "Complete" /\ owner # "Pending"
              IN /\ queue' = IF stale THEN queue ELSE Append(queue, cmd)
                 /\ sent' = sent + 1
                 /\ UNCHANGED <<now,owner,durable>>
                 /\ Emit(sent, Last + 2 - sent, cmd, IF stale THEN "NotFound" ELSE "Ok", "-", "-")
Tick == /\ now <= Last /\ (sent = 2 \/ (sent = 1 /\ now < delay))
        /\ LET cmd == IF queue = <<>> THEN "Idle" ELSE Head(queue)
               win == owner = "Pending" /\ cmd # "Idle"
               result == IF cmd = "Complete" /\ owner = "Cancel" THEN "NotFound" ELSE "Ok"
           IN /\ now' = now + 1 /\ UNCHANGED sent
              /\ queue' = IF cmd = "Idle" THEN queue ELSE Tail(queue)
              /\ owner' = IF win THEN cmd ELSE owner
              /\ durable' = IF win THEN Journal(cmd) ELSE durable
              /\ Emit(2, now, "Tick", result, IF win THEN durable' ELSE "-", IF win THEN Trace(cmd) ELSE "-")
Service == UNCHANGED <<first,delay>> /\ (Deliver \/ Tick)
Done == now > Last
Next == Service \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
Fifo == /\ sent \in 0..2 /\ Len(queue) <= 2 /\ now <= Last + 1
        /\ (now = 0 => owner = "Pending" /\ durable = "-")
        /\ (now > 0 => owner = first /\ durable = Journal(first))
        /\ (now = 0 => Len(queue) = sent)
        /\ (owner = "Cancel" => queue = IF delay = 0 /\ now = 1 THEN <<"Complete">> ELSE <<>>)
        /\ (Done => sent = 2 /\ queue = <<>>)
OneCommit == [][durable # "-" => UNCHANGED <<durable,owner>>]_vars
QueueDrains == <>Done
====
