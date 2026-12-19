---- MODULE ActionQueue ----
EXTENDS Naturals, Sequences, TLC

\* Bounded action-completion queue model of
\* vb_runtime::action_queue::BoundedActionCompletionQueue.
\*
\* Variables (refinement map):
\*   capacity  -- ActionQueueCapacity chosen by the case; constructor parameter.
\*   items     -- VecDeque<ActionTicket>, modeled as a sequence of warning depths.
\*   depth     -- len() of the queue (Len(items)).
\*   channel   -- warning FIFO contents; None models a dropped Receiver.
\*   outcome   -- most recent BackpressureWarningOutcome, "" before the first op.
\*   warnCap   -- sync_channel bound (Some means the backpressure sender exists).
\*
\* Constants:
\*   Capacity -- queue capacity in 1..3; warnCap = Capacity unless NoChannel.
\*   NoChannel -- TRUE models a queue built without a warning channel.
\*   Seq -- next ticket sequence number issued by the producer (bounded by 3).
\*
\* TLC actions map to Rust (all reachable from Next):
\*   Enqueue      -- enqueue() success arm (push_back inside capacity).
\*   EnqueueRefused -- enqueue() QueueFull arm (len >= capacity, push refused).
\*   Dequeue      -- dequeue() returning Some (pop_front).
\*   Drain       -- dequeue() returning None on an empty queue (drain end marker).
\*   WarnDelivered -- try_send(BackpressureWarning) -> Ok.
\*   WarnChannelFull -- try_send -> TrySendError::Full.
\*   WarnChannelDisconnected -- try_send -> TrySendError::Disconnected.
\*   WarnNotSent -- depth < threshold, or no channel: no warning attempted.
CONSTANTS Capacity, NoChannel
CONSTANT Seq

VARIABLES capacity, items, channel, outcome, warnCap, issued
vars == <<capacity, items, channel, outcome, warnCap, issued>>

Ticket == Seq

Threshold == Max(Capacity, 1)
WarningsFull == Len(channel) = Capacity
Disconnected == channel = "DROPPED"
NoWarnChannel == NoChannel \/ Disconnected
WarnOutcome(depth) ==
    IF depth < Threshold THEN "NotSent"
    ELSE IF NoWarnChannel THEN "Disconnected"
    ELSE IF WarningsFull THEN "ChannelFull"
    ELSE "Delivered"

Init == /\ capacity = Capacity
        /\ items = <<>>
        /\ channel = IF NoChannel THEN "NONE" ELSE <<>>
        /\ outcome = ""
        /\ warnCap = IF NoChannel THEN 0 ELSE Capacity
        /\ issued = 0

Enqueue ==
    /\ Len(items) < Capacity
    /\ items' = Append(items, Ticket)
    /\ issued' = issued
    /\ outcome' = WarnOutcome(Len(items) + 1)
    /\ channel' = CASE outcome' = "Delivered" -> Append(channel, Len(items) + 1)
                  [] OTHER -> channel
    /\ UNCHANGED <<capacity, warnCap>>
    /\ Emit("Enqueue", outcome', Len(items) + 1, issued')

EnqueueRefused ==
    /\ Len(items) >= Capacity
    /\ issued' = issued
    /\ outcome' = "NotSent"
    /\ UNCHANGED <<capacity, items, channel, warnCap>>
    /\ Emit("EnqueueRefused", "QueueFull", Len(items), issued')

Dequeue ==
    /\ Len(items) > 0
    /\ items' = Tail(items)
    /\ issued' = issued
    /\ outcome' = ""
    /\ UNCHANGED <<capacity, channel, warnCap>>
    /\ Emit("Dequeue", "-", Len(items) - 1, issued')

Drain ==
    /\ items = <<>>
    /\ issued' = issued
    /\ outcome' = ""
    /\ UNCHANGED <<capacity, items, channel, warnCap>>
    /\ Emit("Drain", "-", 0, issued')

Warning ==
    /\ outcome' \in {"Delivered", "ChannelFull", "Disconnected", "NotSent"}
    /\ issued' = issued
    /\ UNCHANGED <<capacity, items, channel, warnCap>>
    /\ Emit("Warning", outcome', Len(items), issued')

Next == Enqueue \/ EnqueueRefused \/ Dequeue \/ Drain \/ Warning
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

TypeOK ==
    /\ capacity = Capacity
    /\ items \in Seq(Ticket)
    /\ Len(items) <= Capacity
    /\ channel \in {"NONE", "DROPPED", Seq(Ticket)}
    /\ outcome \in {"", "NotSent", "Delivered", "ChannelFull", "Disconnected"}
    /\ warnCap \in {0, Capacity}
    /\ issued \in 0..Seq

Safety ==
    /\ Len(items) <= Capacity
    /\ (outcome = "Delivered" => Len(channel) > 0)
    /\ (outcome \in {"ChannelFull", "Disconnected"} => ~NoChannel)
    /\ (NoChannel => channel = "NONE" /\ outcome \notin {"Delivered", "ChannelFull"})
    /\ (outcome = "Disconnected" <=> (NoWarnChannel /\ outcome # "NotSent"))
    /\ (outcome = "ChannelFull" => ~NoWarnChannel /\ WarningsFull)
    /\ (outcome = "Delivered" => ~NoWarnChannel /\ ~WarningsFull)

CapacityRefusal ==
    [][Len(items) >= Capacity => items' = items]_items

Fifo ==
    \A i \in 1..Len(items) : items[i] = Ticket

NoSilentLoss ==
    [][Len(items) > 0 => Len(items') >= Len(items) - 1]_items

QueueDrains == <>(items = <<>>)
EventuallyWarned == <>(outcome # "")
====
