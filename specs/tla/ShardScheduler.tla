










---- MODULE ShardScheduler ----

EXTENDS Integers, Sequences, TLC, FiniteSets

CONSTANT ShardId, RunId, ActionId

MAX_COMMAND_QUEUE_CAPACITY == 65536


Command == [type: {"Submit", "Resume", "ActionCompleted", "ActionFailed",
                   "AskAnswered", "TimerFired", "Cancel", "Inspect", "Shutdown"},
             run: RunId, action: ActionId]

VARIABLES
    queues,
    shard_status,
    total_processed


ShardState == [queue: Seq(Command), shutting_down: BOOLEAN]

Init ==
    /\ queues = [s \in ShardId |-> <<[type |-> "Submit", run |-> 1, action |-> 1]>>]
    /\ shard_status = [s \in ShardId |-> FALSE]
    /\ total_processed = 0





Tick(s) ==
    /\ shard_status[s] = FALSE
    /\ LET q == queues[s] IN
            IF Len(q) = 0 THEN
                
                /\ queues' = queues
                /\ UNCHANGED <<shard_status, total_processed>>
        ELSE
            
            LET cmd == Head(q) IN
            LET remaining == Tail(q) IN
            IF cmd.type = "Shutdown" THEN
                
                /\ queues' = [queues EXCEPT ![s] = remaining]
                /\ shard_status' = [shard_status EXCEPT ![s] = TRUE]
            ELSE
                /\ queues' = [queues EXCEPT ![s] = remaining]
                /\ UNCHANGED shard_status
    /\ total_processed' = total_processed + 1




TickAll ==
    \E s \in ShardId :
        /\ Len(queues[s]) > 0
        /\ Tick(s)

TickAllProgress ==
    
    <>( \A s \in ShardId : Len(queues[s]) = 0 \/ shard_status[s] = TRUE )





ShutdownGraceful ==
    /\ \E s \in ShardId :
        /\ shard_status[s] = FALSE
        /\ LET q == queues[s] IN
            IF Len(q) = 0 THEN
                
                /\ queues' = queues
                /\ UNCHANGED <<shard_status, total_processed>>
            ELSE
                IF Head(q).type = "Shutdown" THEN
                    /\ queues' = [queues EXCEPT ![s] = Tail(q)]
                    /\ shard_status' = [shard_status EXCEPT ![s] = TRUE]
                ELSE
                    /\ queues' = [queues EXCEPT ![s] = Tail(q)]
                    /\ UNCHANGED shard_status
    /\ total_processed' = total_processed + 1


AllDrained ==
    \A s \in ShardId : Len(queues[s]) = 0 \/ shard_status[s] = TRUE


ShutdownProgress ==
    <>(AllDrained)


QueueBounded ==
    \A s \in ShardId : Len(queues[s]) <= MAX_COMMAND_QUEUE_CAPACITY


TickOneCommand ==
    \A s \in ShardId :
        /\ shard_status[s] = FALSE
        /\ Len(queues[s]) > 0
        => Len(queues[s])' = Len(queues[s]) - 1

SubmitCommand(s) ==
    /\ shard_status[s] = FALSE
    /\ Len(queues[s]) < MAX_COMMAND_QUEUE_CAPACITY
    /\ \E run \in RunId, action \in ActionId :
        queues' = [queues EXCEPT ![s] = Append(queues[s], [type |-> "Submit", run |-> run, action |-> action])]
    /\ UNCHANGED <<shard_status, total_processed>>

Next ==
    \/ \E s \in ShardId : Tick(s)
    \/ \E s \in ShardId : SubmitCommand(s)
    \/ ShutdownGraceful

Spec == Init /\ [][Next]_<<queues, shard_status, total_processed>>

StateConstraint ==
    /\ Len(queues[1]) <= 3
    /\ total_processed <= 5


THEOREM Spec => []QueueBounded
THEOREM Spec => [][TickOneCommand]_<<queues, shard_status, total_processed>>
THEOREM Spec => [][AllDrained]_<<queues, shard_status, total_processed>>

====
