---- MODULE ShardScheduler ----
EXTENDS Naturals, Sequences

\* A projection of successful Shard::enqueue, tick_inner, dispatch_control
\* and quiesce_for_shutdown. Inspect stands for an ordinary queued command
\* without follow-up work. No timers, fences, dispatch failures or refills.
\* A tick models one shard visit, not an entire Runtime::tick_all sweep.
CONSTANTS ShardCount, RunId, Capacity, MaxAccepted
MAX_COMMAND_QUEUE_CAPACITY == 65536
ASSUME /\ ShardCount \in Nat \ {0}
       /\ Capacity \in 1..MAX_COMMAND_QUEUE_CAPACITY
       /\ MaxAccepted \in Nat
       /\ RunId # {}

ShardId == 1..ShardCount
Command == [type : {"Inspect"}, run : RunId] \cup {[type |-> "Shutdown"]}

VARIABLES queues, shard_status, accepted, total_processed, draining
vars == <<queues, shard_status, accepted, total_processed, draining>>

Init ==
    /\ queues = [s \in ShardId |-> <<>>]
    /\ shard_status = [s \in ShardId |-> FALSE]
    /\ accepted = 0
    /\ total_processed = 0
    /\ draining = FALSE

SubmitCommand(s) ==
    /\ ~draining /\ ~shard_status[s]
    /\ Len(queues[s]) < Capacity
    /\ accepted < MaxAccepted
    /\ \E cmd \in Command : queues' = [queues EXCEPT ![s] = Append(@, cmd)]
    /\ accepted' = accepted + 1
    /\ UNCHANGED <<shard_status, total_processed, draining>>

\* Dispatching Shutdown stops the shard immediately. The tail behind
\* that command stays pending and must not be counted as processed.
Tick(s) ==
    /\ ~shard_status[s] /\ Len(queues[s]) > 0
    /\ queues' = [queues EXCEPT ![s] = Tail(@)]
    /\ shard_status' = [shard_status EXCEPT ![s] = (Head(queues[s]).type = "Shutdown")]
    /\ total_processed' = total_processed + 1
    /\ UNCHANGED <<accepted, draining>>

NormalTick == /\ ~draining
              /\ \E s \in ShardId : Tick(s)

ShutdownGraceful ==
    /\ ~draining
    /\ draining' = TRUE
    /\ UNCHANGED <<queues, shard_status, accepted, total_processed>>

\* shutdown::quiesce visits shards in order, without concurrent enqueue.
\* Each open queue drains to empty or the first explicit Shutdown.
Quiesce ==
    \E s \in ShardId :
        /\ ~shard_status[s]
        /\ \A previous \in 1..(s-1) : shard_status[previous]
        /\ IF Len(queues[s]) > 0 THEN Tick(s)
           ELSE /\ shard_status' = [shard_status EXCEPT ![s] = TRUE]
                /\ UNCHANGED <<queues, accepted, total_processed, draining>>

DrainStep == draining /\ Quiesce
AllStopped == \A s \in ShardId : shard_status[s]
AllDrained == \A s \in ShardId : Len(queues[s]) = 0 \/ shard_status[s]

Next ==
    \/ \E s \in ShardId : SubmitCommand(s)
    \/ NormalTick
    \/ ShutdownGraceful
    \/ DrainStep
    \/ /\ draining /\ AllStopped /\ UNCHANGED vars

Spec == Init /\ [][Next]_vars /\ WF_vars(NormalTick) /\ WF_vars(DrainStep)

QueueBounded ==
    \A s \in ShardId :
        /\ Len(queues[s]) <= Capacity
        /\ \A i \in DOMAIN queues[s] : queues[s][i] \in Command

RECURSIVE Pending(_)
Pending(n) == IF n = 0 THEN 0 ELSE Len(queues[n]) + Pending(n - 1)
Accounting ==
    /\ accepted \in 0..MaxAccepted
    /\ total_processed \in 0..accepted
    /\ total_processed + Pending(ShardCount) = accepted

\* An enqueue or a change of shutdown phase is not a dequeue. For a
\* dequeue, independently check the removed head and every peer queue.
TickOneCommand ==
    total_processed' # total_processed =>
        /\ total_processed' = total_processed + 1
        /\ \E s \in ShardId :
            /\ ~shard_status[s] /\ Len(queues[s]) > 0
            /\ (draining => (\A previous \in 1..(s-1) : shard_status[previous]))
            /\ queues[s] = <<Head(queues[s])>> \o queues'[s]
            /\ shard_status'[s] = (Head(queues[s]).type = "Shutdown")
            /\ \A other \in ShardId \ {s} :
                /\ queues'[other] = queues[other]
                /\ shard_status'[other] = shard_status[other]

PreserveStopped ==
    \A s \in ShardId :
        shard_status[s] => (shard_status'[s] /\ queues'[s] = queues[s])

\* Without a dequeue only an empty shard may stop. During quiescence
\* both paths to stopping must respect the runtime's traversal order.
StopAtBoundary ==
    \A s \in ShardId :
        (~shard_status[s] /\ shard_status'[s]) =>
            /\ (total_processed' = total_processed =>
                    (draining /\ Len(queues[s]) = 0 /\ UNCHANGED queues))
            /\ (draining => (\A previous \in 1..(s-1) : shard_status[previous]))

NoAdmissionDuringDrain ==
    draining => (draining' /\ accepted' = accepted)

TickSafety == [][TickOneCommand]_vars
StopSafety == [][PreserveStopped /\ StopAtBoundary /\ NoAdmissionDuringDrain]_vars
\* Finite arrivals and weak fairness of continuously enabled work.
TickAllProgress == <>[]AllDrained
ShutdownProgress == [](draining => <>AllStopped)
====
