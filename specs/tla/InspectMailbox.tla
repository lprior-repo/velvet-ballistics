-------------------------- MODULE InspectMailbox --------------------------
EXTENDS Naturals, TLC, Sequences
\* One shard, one submitted run, two correlations. Zero denotes None.
\* No journal effect or fairness: callers can overwrite a pending snapshot.
VARIABLES pending, before, request, returned
vars == <<pending, before, request, returned>>
Init == pending = 0 /\ before = 0 /\ request = 0 /\ returned = 0
InspectReply(c) == /\ request' = c /\ pending' = c /\ returned' = 0
InspectTake == /\ request' = 0 /\ pending' = 0 /\ returned' = pending
MailboxStep == /\ before' = pending
        /\ (InspectTake \/ \E c \in 1..2 : InspectReply(c))
        /\ PrintT("VBROW:" \o ToString(before') \o "|" \o ToString(request')
                  \o "|" \o ToString(pending') \o "|" \o ToString(returned'))
Next == MailboxStep
Spec == Init /\ [][Next]_vars
TypeOK == {pending, before, request, returned} \subseteq 0..2
LatestReply == request # 0 => pending = request /\ returned = 0
SingleTake == request = 0 => returned = before /\ pending = 0
=============================================================================
