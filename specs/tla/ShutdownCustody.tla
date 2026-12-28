---- MODULE ShutdownCustody ----
EXTENDS Naturals, Sequences, TLC

\* A graceful stop of a server with two shards. Each shard holds one run that
\* waits on a timer and holds quota. Rows are accepted into a queue and reach the
\* disk when the journal is flushed. The stop closes the shards in order, each
\* after its queued commands, then flushes, then gives the quotas back, then drops
\* the timers. Every phase can fail once; the caller may stop again.
Shards == {0, 1}
Faults == {"none", "append", "flush", "quota0", "quota1"}
Attempts == 2

VARIABLES live, timer, quota, queued, closed, asked, refused, backlog,
          phase, fault, attempts, path, reply
custody == <<live, timer, quota, queued, closed, asked, refused, backlog>>
vars == <<custody, phase, fault, attempts, path, reply>>

Each(value) == [s \in Shards |-> value]
Init == /\ live = Each(1) /\ timer = Each(1) /\ quota = Each(1) /\ queued = Each(0)
        /\ closed = Each(FALSE) /\ asked = Each(FALSE) /\ refused = Each(FALSE)
        /\ backlog = TRUE /\ phase = "Up" /\ fault = "none" /\ attempts = 0
        /\ path = "" /\ reply = "-"

Bit(b) == IF b THEN "1" ELSE "0"
Shard(s) == ToString(live'[s]) \o ToString(timer'[s]) \o ToString(quota'[s]) \o ToString(queued'[s])
Emit == PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o Shard(0) \o "|" \o Shard(1)
               \o "|" \o Bit(backlog'))
Join(op) == IF path = "" THEN op ELSE path \o "," \o op

\* A client cancels a run that is still there.
Cancel(s) == /\ phase \in {"Up", "Down"} /\ live[s] = 1 /\ ~asked[s]
             /\ IF closed[s]
                THEN reply' = "Refused" /\ UNCHANGED <<queued, asked>> /\ reply # "Refused"
                ELSE reply' = "Accepted" /\ queued' = [queued EXCEPT ![s] = 1]
                     /\ asked' = [asked EXCEPT ![s] = TRUE]
             /\ path' = Join("cancel" \o ToString(s))
             /\ UNCHANGED <<live, timer, quota, closed, refused, backlog, phase, fault, attempts>>
             /\ Emit

Stop(f) == /\ phase \in {"Up", "Down"} /\ attempts < Attempts /\ attempts' = attempts + 1
           /\ f = "append" => \E s \in Shards : queued[s] = 1
           /\ f \in {"quota0", "quota1"} => quota = Each(1) /\ queued = Each(0)
           /\ phase' = "Close0" /\ fault' = f /\ path' = Join("stop-" \o f) /\ reply' = "-"
           /\ UNCHANGED custody

End(result, next) == /\ reply' = result /\ phase' = next /\ fault' = "none"
                     /\ UNCHANGED path /\ Emit
Go(next) == phase' = next /\ UNCHANGED <<fault, path, reply>>

\* A shard refuses new commands from the moment its stop begins. It writes the
\* queued rows out before it takes a command; a refused write-out takes none.
Close(s, here, next) ==
    /\ phase = here /\ UNCHANGED <<asked, attempts>>
    /\ closed' = [closed EXCEPT ![s] = TRUE]
    /\ IF queued[s] = 0
       THEN UNCHANGED <<live, timer, quota, queued, refused, backlog>> /\ Go(next)
       ELSE IF fault = "flush"
       THEN /\ UNCHANGED <<live, timer, quota, queued, refused, backlog>>
            /\ End("Shard" \o ToString(s), "Up")
       ELSE /\ queued' = [queued EXCEPT ![s] = 0]
            /\ IF fault = "append"
               THEN /\ refused' = [refused EXCEPT ![s] = TRUE] /\ backlog' = FALSE
                    /\ UNCHANGED <<live, timer, quota>>
                    /\ End("Shard" \o ToString(s), "Up")
               ELSE /\ live' = [live EXCEPT ![s] = 0] /\ timer' = [timer EXCEPT ![s] = 0]
                    /\ quota' = [quota EXCEPT ![s] = 0] /\ backlog' = TRUE
                    /\ UNCHANGED refused /\ Go(next)
Flush == /\ phase = "Flush"
         /\ IF fault = "flush"
            THEN UNCHANGED custody /\ End("Journal", "Up")
            ELSE backlog' = FALSE /\ Go("Quota0")
                 /\ UNCHANGED <<live, timer, quota, queued, closed, asked, refused>>
         /\ UNCHANGED attempts
Release(s, here, next) ==
    /\ phase = here /\ UNCHANGED attempts
    /\ IF fault = here \/ (fault = "quota" \o ToString(s))
       THEN UNCHANGED custody /\ End("Quota", "Up")
       ELSE quota' = [quota EXCEPT ![s] = 0] /\ Go(next)
            /\ UNCHANGED <<live, timer, queued, closed, asked, refused, backlog>>
DropTimers == /\ phase = "Timers" /\ timer' = Each(0)
              /\ UNCHANGED <<live, quota, queued, closed, asked, refused, backlog, attempts>>
              /\ End("Down", "Down")

Work == \/ Close(0, "Close0", "Close1") \/ Close(1, "Close1", "Flush") \/ Flush
        \/ Release(0, "Quota0", "Quota1") \/ Release(1, "Quota1", "Timers") \/ DropTimers
Next == Work \/ \E s \in Shards : Cancel(s) \/ \E f \in Faults : Stop(f)
Spec == Init /\ [][Next]_vars /\ WF_vars(Work)

TypeOK == /\ \A s \in Shards : live[s] \in 0..1 /\ timer[s] \in 0..1 /\ quota[s] \in 0..1 /\ queued[s] \in 0..1
          /\ phase \in {"Up", "Down", "Close0", "Close1", "Flush", "Quota0", "Quota1", "Timers"}
          /\ fault \in Faults /\ attempts \in 0..Attempts

\* A run that still waits loses its quota or its timer only after every accepted
\* row is on disk: until then a failed stop has to leave a server that can go on.
CustodyOutlivesTheJournal ==
    \A s \in Shards : live[s] = 1 /\ (quota[s] = 0 \/ timer[s] = 0) => ~backlog
\* A stop that reports success leaves nothing behind.
DownMeansDown == phase = "Down" =>
    /\ ~backlog /\ \A s \in Shards : closed[s] /\ queued[s] = 0 /\ quota[s] = 0 /\ timer[s] = 0
\* An accepted cancel has stopped its run by then, unless its row was refused and
\* that stop attempt reported the shard.
AcceptedCancelRan == phase = "Down" => \A s \in Shards : asked[s] /\ ~refused[s] => live[s] = 0
StopReturns == phase # "Up" ~> phase \in {"Up", "Down"}
====
