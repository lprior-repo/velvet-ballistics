---- MODULE ActionQueue ----
EXTENDS Naturals, Sequences, TLC

\* Atomic calls to vb_runtime/src/action_queue/queue.rs, as in
\* action_queue_dst::seeded_queue_and_warning_schedules. Ticket IDs number
\* successful submissions, not attempts. No assumption of a warning reader.
\* At capacity five, depths four and five both warn. Nine submissions suffice
\* to fill the warning FIFO and try another send without ever reading it.
CONSTANTS Capacities, Tickets
VARIABLES cap, mode, items, warnings, accepted, completed, op, result
vars == <<cap, mode, items, warnings, accepted, completed, op, result>>

Init == /\ cap \in Capacities
        /\ mode \in {"Absent", "Open"}
        /\ items = <<>> /\ warnings = <<>>
        /\ accepted = 0 /\ completed = 0
        /\ op = "Init" /\ result = "None"

Warn(depth) ==
    IF depth < (8 * cap + 9) \div 10 \/ mode = "Absent" THEN "NotSent"
    ELSE IF mode = "Dropped" THEN "ChannelDisconnected"
    ELSE IF Len(warnings) = cap THEN "ChannelFull"
    ELSE "Delivered"

Submit ==
    /\ op' = "Submit"
    /\ UNCHANGED <<cap, mode, completed>>
    /\ IF Len(items) = cap
       THEN /\ result' = "QueueFull:NotSent"
            /\ UNCHANGED <<items, warnings, accepted>>
       ELSE /\ accepted < Tickets
            /\ accepted' = accepted + 1
            /\ items' = Append(items, accepted')
            /\ result' = Warn(Len(items'))
            /\ warnings' = IF result' = "Delivered"
                            THEN Append(warnings, Len(items')) ELSE warnings

Complete ==
    /\ op' = "Complete"
    /\ UNCHANGED <<cap, mode, warnings, accepted>>
    /\ IF items = <<>>
       THEN /\ result' = "Empty" /\ UNCHANGED <<items, completed>>
       ELSE /\ result' = ToString(Head(items)) /\ items' = Tail(items)
            /\ completed' = completed + 1

Read == /\ mode = "Open" /\ op' = "Read"
        /\ UNCHANGED <<cap, mode, items, accepted, completed>>
        /\ IF warnings = <<>>
           THEN /\ result' = "Empty" /\ UNCHANGED warnings
           ELSE /\ result' = ToString(Head(warnings)) /\ warnings' = Tail(warnings)

Disconnect == /\ mode = "Open" /\ mode' = "Dropped"
              /\ op' = "Disconnect" /\ result' = "None" /\ warnings' = <<>>
              /\ UNCHANGED <<cap, items, accepted, completed>>

Next == Submit \/ Complete \/ Read \/ Disconnect
\* Finite submissions and weak fairness of the consumer only.
Spec == Init /\ [][Next]_vars /\ WF_vars(Complete)
QueueDrains == (items # <<>>) ~> (items = <<>>)

NoSilentLoss == /\ completed \in 0..accepted /\ accepted \in 0..Tickets
                /\ Len(items) = accepted - completed /\ Len(items) <= cap
Fifo == /\ \A i \in 1..Len(items) : items[i] = completed + i
        /\ op = "Complete" => IF result = "Empty" THEN items = <<>>
                              ELSE result = ToString(completed)
Safety == /\ Len(warnings) <= cap
          /\ mode # "Open" => warnings = <<>>
          /\ \A d \in 1..Len(warnings) : 4 * cap <= 5 * warnings[d] /\ warnings[d] <= cap

\* Check each observable reply against the PRE-call state, independently of
\* the rounded threshold. A successful send may consume the final free slot.
Submission ==
    IF Len(items) >= cap
    THEN /\ result' = "QueueFull:NotSent" /\ UNCHANGED <<items, warnings, accepted>>
    ELSE /\ accepted' = accepted + 1
         /\ result' = IF 5 * (Len(items) + 1) < 4 * cap \/ mode = "Absent"
                       THEN "NotSent"
                       ELSE IF mode = "Dropped" THEN "ChannelDisconnected"
                       ELSE IF Len(warnings) < cap THEN "Delivered" ELSE "ChannelFull"
         /\ warnings' = IF result' = "Delivered" THEN Append(warnings, Len(items) + 1) ELSE warnings

Replies == /\ op' = "Submit" => Submission
           /\ op' = "Read" => IF Len(warnings) = 0 THEN result' = "Empty"
                               ELSE /\ result' = ToString(warnings[1]) /\ warnings' = Tail(warnings)
           /\ op' = "Complete" => IF Len(items) = 0 THEN result' = "Empty"
                                   ELSE result' = ToString(completed + 1)
ExactReplies == [][Replies]_vars
====
