---- MODULE ShardOwnership ----
EXTENDS Integers, Sequences, FiniteSets, TLC
CONSTANTS RunId, ShardId, QueueBound
ASSUME /\ RunId = {1,2,4} /\ ShardId = {0,1} /\ QueueBound = 2
VARIABLES queues, active, source
vars == <<queues, active, source>>
Idle == -1
Init == /\ queues = [i \in ShardId |-> <<>>]
        /\ active = [i \in ShardId |-> {}] /\ source = Idle
Members(q) == {q[i] : i \in DOMAIN q}
Owners(q,a,r) == {i \in ShardId : r \in Members(q[i]) \cup a[i]}
Queue(q) == CASE Len(q) = 0 -> "-"
              [] Len(q) = 1 -> ToString(q[1])
              [] OTHER -> ToString(q[1]) \o ToString(q[2])
Owner(a,r) == IF r \in a[0] THEN "0" ELSE IF r \in a[1] THEN "1" ELSE "-"
Code(q,a) == Queue(q[0]) \o ":" \o Queue(q[1]) \o ":" \o Owner(a,1) \o Owner(a,2) \o Owner(a,4)
Emit(op,id) == PrintT("VBROW:" \o Code(queues,active) \o "|" \o op \o ToString(id) \o "|" \o Code(queues',active'))
AssignShard(r) ==
    /\ source = Idle /\ Owners(queues,active,r) = {}
    /\ Len(queues[r % 2]) < QueueBound
    /\ queues' = [queues EXCEPT ![r % 2] = Append(@,r)]
    /\ UNCHANGED <<active,source>> /\ Emit("A",r)
Activate(i) ==
    /\ source = Idle /\ queues[i] # <<>>
    /\ queues' = [queues EXCEPT ![i] = Tail(@)]
    /\ active' = [active EXCEPT ![i] = @ \cup {Head(queues[i])}]
    /\ UNCHANGED source /\ Emit("X",i)
InitiateTransfer(i) ==
    /\ source = Idle /\ queues[i] # <<>>
    /\ source' = i /\ UNCHANGED <<queues,active>>
Fits == Len(queues[0]) + Len(queues[1]) <= QueueBound
CompleteTransfer ==
    /\ source # Idle /\ Fits
    /\ queues' = [queues EXCEPT ![source] = <<>>, ![1-source] = @ \o queues[source]]
    /\ source' = Idle /\ UNCHANGED active /\ Emit("M",source)
AbortTransfer ==
    /\ source # Idle /\ ~Fits /\ source' = Idle
    /\ UNCHANGED <<queues,active>> /\ Emit("R",source)
\* Even when both queues fit, staging may be abandoned before the target
\* fence (B), or validation may find a checked-out source run (P).
\* Both cuts restore the exact pre-transfer FIFOs and release the fences.
AbortStaged(i,cut) ==
    /\ source = Idle /\ queues[i] # <<>> /\ Fits
    /\ queues' = queues
    /\ UNCHANGED <<source,active>> /\ Emit(cut,i)
Transfer == CompleteTransfer \/ AbortTransfer
Next == \/ \E r \in RunId : AssignShard(r)
        \/ \E i \in ShardId : Activate(i) \/ InitiateTransfer(i)
        \/ Transfer
        \/ \E i \in ShardId, cut \in {"B","P"} : AbortStaged(i,cut)
        \/ /\ UNION {active[i] : i \in ShardId} = RunId /\ UNCHANGED vars
Spec == Init /\ [][Next]_vars /\ WF_vars(Transfer)
TypeOK == /\ source \in ShardId \cup {Idle}
          /\ queues \in [ShardId -> Seq(RunId)] /\ active \in [ShardId -> SUBSET RunId]
SingleOwner == \A r \in RunId : Cardinality(Owners(queues,active,r)) <= 1
QueueMembership == \A i \in ShardId :
    /\ Len(queues[i]) <= QueueBound /\ Cardinality(Members(queues[i])) = Len(queues[i])
    /\ Members(queues[i]) \cap active[i] = {}
NoPendingTransferConflict == source # Idle => queues[source] # <<>>
PreservesCustody ==
    /\ \A i \in ShardId : active[i] \subseteq active'[i]
    /\ \A r \in RunId : LET old == Owners(queues,active,r) new == Owners(queues',active',r) IN
         /\ (old # {} => new # {})
         /\ (old # new => IF old = {} THEN new = {r % 2} ELSE old = {source} /\ new = {1-source})
    /\ (source # Idle => /\ source' = Idle /\ UNCHANGED active
                         /\ IF Fits THEN /\ queues'[source] = <<>>
                                         /\ queues'[1-source] = queues[1-source] \o queues[source]
                                    ELSE UNCHANGED queues)
RollbackFIFO == [][(source = Idle /\ source' = Idle /\ UNCHANGED active
                    /\ Len(queues[0]) + Len(queues[1]) = Len(queues'[0]) + Len(queues'[1]))
                   => UNCHANGED queues]_vars
TransferConsistency == [][PreservesCustody]_vars
EventuallySettled == (source # Idle) ~> (source = Idle)
====
