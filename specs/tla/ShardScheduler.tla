---- MODULE ShardScheduler ----
EXTENDS Naturals, Sequences, TLC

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

CommandCode(cmd) == IF cmd.type = "Shutdown" THEN 3 ELSE cmd.run
RECURSIVE QueueCode(_)
QueueCode(queue) == IF Len(queue) = 0 THEN 0
                    ELSE CommandCode(Head(queue)) + 4 * QueueCode(Tail(queue))
BoolCode(value) == IF value THEN 1 ELSE 0
StateText(qs, status, count, processed, phase) ==
    ToString(QueueCode(qs[1])) \o "," \o ToString(QueueCode(qs[2])) \o ","
    \o ToString(BoolCode(status[1])) \o "," \o ToString(BoolCode(status[2])) \o ","
    \o ToString(count) \o "," \o ToString(processed) \o "," \o ToString(BoolCode(phase))
State == StateText(queues, shard_status, accepted, total_processed, draining)
Edge(kind, s, command) ==
    PrintT("VBROW:E|" \o kind \o "|" \o ToString(s) \o "|" \o ToString(command)
           \o "|" \o State \o "|" \o State')

SubmitCommand(s) ==
    /\ ~draining /\ ~shard_status[s]
    /\ Len(queues[s]) < Capacity
    /\ accepted < MaxAccepted
    /\ \E cmd \in Command : queues' = [queues EXCEPT ![s] = Append(@, cmd)]
    /\ accepted' = accepted + 1
    /\ UNCHANGED <<shard_status, total_processed, draining>>
    /\ Edge("A", s, CommandCode(queues'[s][Len(queues'[s])]))

Tick(s) ==
    /\ ~shard_status[s] /\ Len(queues[s]) > 0
    /\ queues' = [queues EXCEPT ![s] = Tail(@)]
    /\ shard_status' = [shard_status EXCEPT ![s] = (Head(queues[s]).type = "Shutdown")]
    /\ total_processed' = total_processed + 1
    /\ UNCHANGED <<accepted, draining>>
    /\ Edge("T", s, CommandCode(Head(queues[s])))

NormalTick(s) == ~draining /\ Tick(s)

ShutdownGraceful ==
    /\ ~draining
    /\ draining' = TRUE
    /\ UNCHANGED <<queues, shard_status, accepted, total_processed>>
    /\ Edge("G", 0, 0)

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
    \/ \E s \in ShardId : NormalTick(s)
    \/ ShutdownGraceful
    \/ DrainStep
    \/ /\ draining /\ AllStopped /\ UNCHANGED vars
Spec == Init /\ [][Next]_vars /\ (\A s \in ShardId : WF_vars(NormalTick(s))) /\ WF_vars(DrainStep)

TypeOK ==
    /\ queues \in [ShardId -> Seq(Command)]
    /\ shard_status \in [ShardId -> BOOLEAN]
    /\ accepted \in 0..MaxAccepted
    /\ total_processed \in 0..accepted
    /\ draining \in BOOLEAN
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
StopAtBoundary ==
    \A s \in ShardId :
        (~shard_status[s] /\ shard_status'[s]) =>
            /\ (total_processed' = total_processed =>
                    (draining /\ Len(queues[s]) = 0 /\ UNCHANGED queues))
            /\ (draining => (\A previous \in 1..(s-1) : shard_status[previous]))
NoAdmissionDuringDrain == draining => (draining' /\ accepted' = accepted)
TickSafety == [][TickOneCommand]_vars
StopSafety == [][PreserveStopped /\ StopAtBoundary /\ NoAdmissionDuringDrain]_vars
TickAllProgress == <>[]AllDrained
ShutdownProgress == [](draining => <>AllStopped)

RECURSIVE QuiesceConsumed(_)
QuiesceConsumed(queue) ==
    IF Len(queue) = 0 THEN <<>>
    ELSE IF Head(queue).type = "Shutdown" THEN <<Head(queue)>>
    ELSE <<Head(queue)>> \o QuiesceConsumed(Tail(queue))
RECURSIVE QuiesceRemainder(_)
QuiesceRemainder(queue) ==
    IF Len(queue) = 0 THEN <<>>
    ELSE IF Head(queue).type = "Shutdown" THEN Tail(queue)
    ELSE QuiesceRemainder(Tail(queue))
Inventory ==
    /\ PrintT("VBROW:S|" \o State)
    /\ \A s \in ShardId :
        /\ IF ~draining /\ Len(queues[s]) = Capacity /\ ~shard_status[s]
           THEN PrintT("VBROW:R|F|" \o ToString(s) \o "|"
                       \o StateText(queues, shard_status, accepted, total_processed, draining))
           ELSE TRUE
        /\ IF ~draining /\ shard_status[s]
           THEN PrintT("VBROW:R|S|" \o ToString(s) \o "|"
                       \o StateText(queues, shard_status, accepted, total_processed, draining))
           ELSE TRUE
        /\ IF draining /\ ~shard_status[s]
              /\ \A previous \in 1..(s-1) : shard_status[previous]
           THEN LET consumed == QuiesceConsumed(queues[s])
                    afterQueues == [queues EXCEPT ![s] = QuiesceRemainder(queues[s])]
                    afterStatus == [shard_status EXCEPT ![s] = TRUE]
                    afterProcessed == total_processed + Len(consumed)
                IN PrintT("VBROW:E|Q|" \o ToString(s) \o "|" \o ToString(QueueCode(consumed))
                          \o "|" \o StateText(queues, shard_status, accepted, total_processed, draining)
                          \o "|" \o StateText(afterQueues, afterStatus, accepted, afterProcessed, draining))
           ELSE TRUE
Export == []Inventory
====
