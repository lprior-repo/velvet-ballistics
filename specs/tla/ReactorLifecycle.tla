---- MODULE ReactorLifecycle ----
EXTENDS Naturals, Sequences, TLC

CONSTANT Cases

VARIABLES caseId, pc, alive, buffered, readReady, writeReady, pending, lastActivity, now, reply
vars == <<caseId, pc, alive, buffered, readReady, writeReady, pending, lastActivity, now, reply>>

Ops(c) == CASE c = "partial" -> <<"PartialInput", "WouldBlock", "Complete">>
             [] c = "wouldblock" -> <<"WouldBlock">>
             [] c = "complete" -> <<"Complete">>
             [] c = "drain" -> <<"QueueResponse", "BlockedWrite", "Drain">>
             [] c = "peerclose" -> <<"PeerClose">>
             [] c = "expired" -> <<"ClockAtDeadline", "Expire">>
             [] c = "deadline" -> <<"ClockAtDeadline", "DeadlineComplete", "EvictAtDeadline">>

Init == /\ caseId \in Cases
        /\ pc = 1
        /\ alive = TRUE
        /\ buffered = 0
        /\ readReady = TRUE
        /\ writeReady = FALSE
        /\ pending = FALSE
        /\ lastActivity = 0
        /\ now = 0
        /\ reply = "None"

PlanLength == Len(Ops(caseId))
CurrentOp == Ops(caseId)[pc]
Bit(value) == IF value THEN "1" ELSE "0"

Advance ==
  /\ pc <= PlanLength
  /\ CASE CurrentOp = "PartialInput" ->
         /\ buffered' = 2
         /\ readReady' = FALSE
         /\ UNCHANGED <<alive, writeReady, pending, lastActivity, now, reply>>
       [] CurrentOp = "WouldBlock" ->
         /\ readReady' = FALSE
         /\ UNCHANGED <<alive, buffered, writeReady, pending, lastActivity, now, reply>>
       [] CurrentOp = "Complete" ->
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ lastActivity' = 0
         /\ reply' = "Healthy"
         /\ UNCHANGED <<alive, now>>
       [] CurrentOp = "QueueResponse" ->
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = TRUE
         /\ pending' = TRUE
         /\ lastActivity' = 0
         /\ UNCHANGED <<alive, now, reply>>
       [] CurrentOp = "BlockedWrite" ->
         /\ pending /\ writeReady
         /\ writeReady' = FALSE
         /\ UNCHANGED <<alive, buffered, readReady, pending, lastActivity, now, reply>>
       [] CurrentOp = "Drain" ->
         /\ pending /\ ~writeReady
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ reply' = "Healthy"
         /\ UNCHANGED <<alive, lastActivity, now>>
       [] CurrentOp = "PeerClose" ->
         /\ alive' = FALSE
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ UNCHANGED <<lastActivity, now, reply>>
       [] CurrentOp = "ClockAtDeadline" ->
         /\ now' = 10
         /\ UNCHANGED <<alive, buffered, readReady, writeReady, pending, lastActivity, reply>>
       [] CurrentOp = "Expire" ->
         /\ alive' = FALSE
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ UNCHANGED <<lastActivity, now, reply>>
       [] CurrentOp = "DeadlineComplete" ->
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ lastActivity' = now
         /\ reply' = "Healthy"
         /\ UNCHANGED <<alive, now>>
       [] CurrentOp = "EvictAtDeadline" ->
         /\ alive' = IF now - lastActivity >= 10 THEN FALSE ELSE alive
         /\ buffered' = IF now - lastActivity >= 10 THEN 0 ELSE buffered
         /\ readReady' = IF now - lastActivity >= 10 THEN FALSE ELSE readReady
         /\ writeReady' = IF now - lastActivity >= 10 THEN FALSE ELSE writeReady
         /\ pending' = IF now - lastActivity >= 10 THEN FALSE ELSE pending
         /\ UNCHANGED <<lastActivity, now, reply>>
  /\ pc' = pc + 1
  /\ UNCHANGED caseId
  /\ PrintT("VBROW:" \o caseId \o "|" \o ToString(pc) \o "|" \o CurrentOp \o "|" \o Bit(alive) \o "|" \o ToString(buffered) \o "|" \o Bit(readReady) \o "|" \o Bit(writeReady) \o "|" \o Bit(pending) \o "|" \o ToString(lastActivity) \o "|" \o ToString(now) \o "|" \o reply \o "|" \o Bit(alive') \o "|" \o ToString(buffered') \o "|" \o Bit(readReady') \o "|" \o Bit(writeReady') \o "|" \o Bit(pending') \o "|" \o ToString(lastActivity') \o "|" \o ToString(now') \o "|" \o reply')

Next == Advance \/ (pc > PlanLength /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)

TypeOK == /\ caseId \in Cases
          /\ pc \in 1..(PlanLength + 1)
          /\ alive \in BOOLEAN
          /\ buffered \in 0..2
          /\ readReady \in BOOLEAN
          /\ writeReady \in BOOLEAN
          /\ pending \in BOOLEAN
          /\ lastActivity \in {0, 10}
          /\ now \in {0, 10}
          /\ reply \in {"None", "Healthy"}

ReactorSafety == /\ (writeReady => pending)
                 /\ (pending => alive /\ reply = "None" /\ buffered = 0)
                 /\ (~alive => /\ ~readReady /\ ~writeReady /\ ~pending)
                 /\ (reply = "Healthy" => alive)
                 /\ now >= lastActivity
                 /\ (caseId = "partial" /\ pc \in {2, 3} => buffered = 2)
FiniteProgress == <> (pc = PlanLength + 1)
====
