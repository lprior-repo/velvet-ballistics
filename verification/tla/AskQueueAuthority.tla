---- MODULE AskQueueAuthority ----
EXTENDS Naturals, Sequences, TLC
VARIABLES first, second, order, pc, pending, gate, inbox, acks, journal, fatal
vars == <<first, second, order, pc, pending, gate, inbox, acks, journal, fatal>>
Results == {"Complete", "Fail"}
Stops == {"CancelQueued", "KillQueued"}
Orders == {"Queued", "Late", "GateBefore", "GateQueued", "StorageFault"} \cup Stops
StopRows == << <<"Abandoned",1>>, <<IF order = "CancelQueued" THEN "Cancelled" ELSE "Killed",1>> >>
ResultRows(kind) ==
    CASE kind = "Fail" -> << <<"Fail",1>>, <<"RunFailed",1>>, <<"RetryCheckpoint",2>> >>
      [] kind = "Complete" -> << <<"Complete",1>>, <<"StartFinish",1>>, <<"SucceedFinish",1>>, <<"Finished",1>> >>
      [] kind = "Ask" -> << <<"Ask",1>> >>
Init == /\ \/ /\ first \in Results /\ second \in Results /\ order \in Orders
           \/ /\ first = "Ask" /\ second \in {"Ask", "Legacy"} /\ order \in {"Queued", "Late"}
        /\ pc = 0 /\ pending = 1 /\ gate = FALSE /\ inbox = <<>> /\ acks = <<>> /\ journal = <<>> /\ fatal = FALSE
Receive(kind,next) ==
    LET owned == pending = 1 /\ ~gate /\ kind # "Legacy"
        ahead == IF pc = 1 /\ order \in ({"GateQueued"} \cup Stops) THEN 1 ELSE 0
        queued == IF owned THEN Append(inbox, <<kind, 1>>) ELSE inbox
    IN
    /\ inbox' = queued
    /\ acks' = Append(acks, <<IF owned THEN "Ack" ELSE "Refuse",
                              ahead + Len(inbox), ahead + Len(queued)>>)
    /\ pc' = next
    /\ UNCHANGED <<pending,gate,journal,fatal>>
Drain(next) ==
    LET available == Len(inbox) > 0
        owned == IF available THEN Head(inbox)[2] = pending /\ ~gate ELSE FALSE
        fault == owned /\ order = "StorageFault"
        apply == owned /\ ~fault
    IN /\ inbox' = IF available THEN Tail(inbox) ELSE inbox
       /\ journal' = IF apply THEN journal \o ResultRows(Head(inbox)[1]) ELSE journal
       /\ pending' = IF apply THEN (IF Head(inbox)[1] = "Ask" THEN 2 ELSE 0) ELSE pending
       /\ fatal' = fault /\ pc' = IF fault THEN 6 ELSE next
       /\ UNCHANGED <<acks,gate>>
Next == CASE pc = 0 -> /\ gate' = (order = "GateBefore") /\ pc' = 1
                       /\ UNCHANGED <<pending,inbox,acks,journal,fatal>>
          [] pc = 1 -> Receive(first,2)
          [] pc = 2 -> IF order = "Late" THEN Drain(3) ELSE
                       /\ gate' = (gate \/ order = "GateQueued")
                       /\ pending' = IF order \in Stops THEN 0 ELSE pending
                       /\ journal' = IF order \in Stops THEN StopRows ELSE journal
                       /\ pc' = 3 /\ UNCHANGED <<inbox,acks,fatal>>
          [] pc = 3 -> Receive(second,4)
          [] pc = 4 -> Drain(5)
          [] pc = 5 -> Drain(6)
          [] OTHER -> UNCHANGED <<pc,pending,gate,inbox,acks,journal,fatal>>
SpecNext == Next /\ UNCHANGED <<first,second,order>>
Spec == Init /\ [][SpecNext]_vars /\ WF_vars(SpecNext)
TypeOK == /\ pending \in 0..2 /\ pc \in 0..6 /\ gate \in BOOLEAN /\ fatal \in BOOLEAN
          /\ Len(inbox) <= 2 /\ Len(acks) <= 2
SingleOutcome == IF order \in Stops
                 THEN IF pc >= 3 THEN journal = StopRows /\ pending = 0 ELSE journal = <<>>
                 ELSE /\ journal = <<>> \/ journal = ResultRows(first)
                      /\ (gate \/ order = "StorageFault") => journal = <<>>
                      /\ (pc = 6 /\ ~gate /\ order # "StorageFault") => journal = ResultRows(first)
Outcome == IF journal = <<>> THEN "None"
           ELSE IF Head(journal)[1] = "Abandoned" THEN "Unknown" ELSE Head(journal)[1]
UnknownUntilReceipt == (Outcome = "Unknown") <=> (order \in Stops /\ pc >= 3)
PreserveAuthority == pending = 2 => journal = << <<"Ask",1>> >>
OnlyStorageStops == pc = 6 => (fatal <=> order = "StorageFault")
HealthyProgress == <> (pc = 6)
AdmissionPreservesState == pc \in {1,3} => UNCHANGED <<pending,gate,journal,fatal>>
AdmissionOnly == [][AdmissionPreservesState]_vars
ReceiptDepth == \A i \in DOMAIN acks :
                   LET a == acks[i] IN
                   /\ a[2] \in 0..1 /\ a[3] \in 0..2
                   /\ a[3] = a[2] + (IF a[1] = "Ack" THEN 1 ELSE 0)
Effects == IF gate THEN <<"GateOpened">>
           ELSE IF fatal THEN <<"Collision">>
           ELSE [i \in DOMAIN journal |-> journal[i][1]]
Effect(i) == IF i \in DOMAIN Effects THEN Effects[i] ELSE "-"
Export == pc # 6 \/ PrintT(<<"AUTH",first,second,order,acks[1][1],acks[2][1],
          Outcome, pending, IF fatal THEN "Fatal" ELSE "Healthy",
          acks[1][2],acks[1][3],acks[2][2],acks[2][3],Effect(1),Effect(2),Effect(3),Effect(4)>>)
====
