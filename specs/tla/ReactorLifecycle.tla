---- MODULE ReactorLifecycle ----
EXTENDS Naturals, Sequences, TLC

CONSTANT Cases

VARIABLES caseId, pc, alive, buffered, readReady, writeReady, pending, lastActivity, now, writeOffset, effects, reply
vars == <<caseId, pc, alive, buffered, readReady, writeReady, pending, lastActivity, now, writeOffset, effects, reply>>

ReplayCases == {"partial", "wouldblock", "complete", "drain", "peerclose", "expired", "deadline", "ordered", "writeoffset", "badmagic"}
Ops(c) == CASE c = "partial" -> <<"PartialInput", "WouldBlock", "Complete">>
             [] c = "wouldblock" -> <<"WouldBlock">>
             [] c = "complete" -> <<"Complete">>
             [] c = "drain" -> <<"QueueResponse", "BlockedWrite", "Drain">>
             [] c = "peerclose" -> <<"PeerClose">>
             [] c = "expired" -> <<"ClockAtDeadline", "Expire">>
             [] c = "deadline" -> <<"ClockAtDeadline", "DeadlineComplete", "EvictAtDeadline">>
             [] c = "ordered" -> <<"Complete", "CompleteAgain">>
             [] c = "writeoffset" -> <<"QueueOffsetBuffer", "BlockedWrite", "ReadyToWrite", "PartialWrite", "InterruptedWrite", "RetryWouldBlock", "ReadyToWrite", "ResumeWrite", "FinishWrite", "FinishResponse">>
             [] c = "badmagic" -> <<"InvalidMagic">>
PlanLength == Len(Ops(caseId))
CurrentOp == Ops(caseId)[pc]
Bit(value) == IF value THEN "1" ELSE "0"

Init == /\ caseId \in Cases
        /\ pc = 1
        /\ alive = TRUE
        /\ buffered = 0
        /\ readReady = TRUE
        /\ writeReady = FALSE
        /\ pending = FALSE
        /\ lastActivity = 0
        /\ now = 0
        /\ writeOffset = 0
        /\ effects = ""
        /\ reply = "None"

Advance ==
  /\ pc <= PlanLength
  /\ CASE CurrentOp = "PartialInput" ->
         /\ buffered' = 2
         /\ readReady' = FALSE
         /\ UNCHANGED <<alive, writeReady, pending, lastActivity, now, writeOffset, effects, reply>>
       [] CurrentOp = "WouldBlock" ->
         /\ readReady' = FALSE
         /\ UNCHANGED <<alive, buffered, writeReady, pending, lastActivity, now, writeOffset, effects, reply>>
       [] CurrentOp = "Complete" ->
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ lastActivity' = 0
         /\ effects' = effects \o "H41"
         /\ reply' = "Healthy"
         /\ UNCHANGED <<alive, now, writeOffset>>
       [] CurrentOp = "CompleteAgain" ->
         /\ reply = "Healthy"
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ lastActivity' = 0
         /\ effects' = effects \o ",H42"
         /\ reply' = "HealthyTwice"
         /\ UNCHANGED <<alive, now, writeOffset>>
       [] CurrentOp = "QueueResponse" ->
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = TRUE
         /\ pending' = TRUE
         /\ lastActivity' = 0
         /\ UNCHANGED <<alive, now, writeOffset, effects, reply>>
       [] CurrentOp = "BlockedWrite" ->
         /\ pending /\ writeReady
         /\ writeReady' = FALSE
         /\ now' = IF caseId = "writeoffset" THEN pc ELSE now
         /\ UNCHANGED <<alive, buffered, readReady, pending, lastActivity, writeOffset, effects, reply>>
       [] CurrentOp = "Drain" ->
         /\ pending /\ ~writeReady
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ effects' = effects \o "H41"
         /\ reply' = "Healthy"
         /\ UNCHANGED <<alive, lastActivity, now, writeOffset>>
       [] CurrentOp = "QueueOffsetBuffer" ->
         /\ writeReady' = TRUE
         /\ pending' = TRUE
         /\ writeOffset' = 0
         /\ UNCHANGED <<alive, buffered, readReady, lastActivity, now, effects, reply>>
       [] CurrentOp = "ReadyToWrite" ->
         /\ pending /\ ~writeReady
         /\ writeReady' = TRUE
         /\ UNCHANGED <<alive, buffered, readReady, pending, lastActivity, now, writeOffset, effects, reply>>
       [] CurrentOp = "PartialWrite" ->
         /\ pending /\ writeReady /\ writeOffset = 0
         /\ writeOffset' = 2
         /\ effects' = "ab"
         /\ now' = pc /\ lastActivity' = pc
         /\ UNCHANGED <<alive, buffered, readReady, writeReady, pending, reply>>
       [] CurrentOp = "InterruptedWrite" ->
         /\ pending /\ writeReady /\ writeOffset = 2
         /\ now' = pc
         /\ UNCHANGED <<alive, buffered, readReady, writeReady, pending, lastActivity, writeOffset, effects, reply>>
       [] CurrentOp = "RetryWouldBlock" ->
         /\ pending /\ writeReady /\ writeOffset = 2
         /\ writeReady' = FALSE
         /\ now' = pc
         /\ UNCHANGED <<alive, buffered, readReady, pending, lastActivity, writeOffset, effects, reply>>
       [] CurrentOp = "ResumeWrite" ->
         /\ pending /\ writeReady /\ writeOffset = 2
         /\ writeOffset' = 5
         /\ effects' = "abcde"
         /\ now' = pc /\ lastActivity' = pc
         /\ UNCHANGED <<alive, buffered, readReady, writeReady, pending, reply>>
       [] CurrentOp = "FinishWrite" ->
         /\ pending /\ writeReady /\ writeOffset = 5
         /\ writeOffset' = 9
         /\ pending' = FALSE
         /\ writeReady' = writeReady
         /\ effects' = "abcdefghi"
         /\ reply' = "Written"
         /\ now' = pc /\ lastActivity' = pc
         /\ UNCHANGED <<alive, buffered, readReady>>
       [] CurrentOp = "FinishResponse" ->
         /\ ~pending /\ writeReady /\ reply = "Written"
         /\ writeReady' = FALSE
         /\ readReady' = TRUE
         /\ now' = pc
         /\ UNCHANGED <<alive, buffered, pending, lastActivity, writeOffset, effects, reply>>
       [] CurrentOp = "PeerClose" ->
         /\ alive' = FALSE
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ UNCHANGED <<lastActivity, now, writeOffset, effects, reply>>
       [] CurrentOp = "InvalidMagic" ->
         /\ alive' = FALSE
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ UNCHANGED <<lastActivity, now, writeOffset, effects, reply>>
       [] CurrentOp = "ClockAtDeadline" ->
         /\ now' = 10
         /\ UNCHANGED <<alive, buffered, readReady, writeReady, pending, lastActivity, writeOffset, effects, reply>>
       [] CurrentOp = "Expire" ->
         /\ alive' = FALSE
         /\ buffered' = 0
         /\ readReady' = FALSE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ UNCHANGED <<lastActivity, now, writeOffset, effects, reply>>
       [] CurrentOp = "DeadlineComplete" ->
         /\ buffered' = 0
         /\ readReady' = TRUE
         /\ writeReady' = FALSE
         /\ pending' = FALSE
         /\ lastActivity' = now
         /\ effects' = effects \o "H41"
         /\ reply' = "Healthy"
         /\ UNCHANGED <<alive, now, writeOffset>>
       [] CurrentOp = "EvictAtDeadline" ->
         /\ alive' = IF now - lastActivity >= 10 THEN FALSE ELSE alive
         /\ buffered' = IF now - lastActivity >= 10 THEN 0 ELSE buffered
         /\ readReady' = IF now - lastActivity >= 10 THEN FALSE ELSE readReady
         /\ writeReady' = IF now - lastActivity >= 10 THEN FALSE ELSE writeReady
         /\ pending' = IF now - lastActivity >= 10 THEN FALSE ELSE pending
         /\ UNCHANGED <<lastActivity, now, writeOffset, effects, reply>>
  /\ pc' = pc + 1
  /\ UNCHANGED caseId
  /\ PrintT("VBROW:" \o caseId \o "|" \o (IF PlanLength >= 10 /\ pc < 10 THEN "0" ELSE "")
        \o ToString(pc) \o "|" \o CurrentOp
        \o "|" \o Bit(alive) \o "|" \o ToString(buffered) \o "|" \o Bit(readReady)
        \o "|" \o Bit(writeReady) \o "|" \o Bit(pending) \o "|" \o ToString(lastActivity)
        \o "|" \o ToString(now) \o "|" \o ToString(writeOffset) \o "|" \o effects \o "|" \o reply
        \o "|" \o Bit(alive') \o "|" \o ToString(buffered') \o "|" \o Bit(readReady')
        \o "|" \o Bit(writeReady') \o "|" \o Bit(pending') \o "|" \o ToString(lastActivity')
        \o "|" \o ToString(now') \o "|" \o ToString(writeOffset') \o "|" \o effects' \o "|" \o reply')

Next == Advance \/ (pc > PlanLength /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)

TypeOK == /\ caseId \in Cases
          /\ pc \in 1..(PlanLength + 1)
          /\ alive \in BOOLEAN
          /\ buffered \in 0..2
          /\ readReady \in BOOLEAN
          /\ writeReady \in BOOLEAN
          /\ pending \in BOOLEAN
          /\ lastActivity \in {0, 4, 8, 9, 10}
          /\ now \in 0..10
          /\ writeOffset \in 0..9
          /\ effects \in {"", "H41", "H41,H42", "ab", "abcde", "abcdefghi"}
          /\ reply \in {"None", "Healthy", "HealthyTwice", "Written"}

ReactorSafety == /\ Cases = ReplayCases
                 /\ (writeReady => pending \/ (caseId = "writeoffset" /\ reply = "Written"))
                 /\ (pending => alive /\ reply = "None" /\ buffered = 0)
                 /\ (~alive => /\ ~readReady /\ ~writeReady /\ ~pending)
                 /\ (reply \in {"Healthy", "HealthyTwice", "Written"} => alive)
                 /\ now >= lastActivity
                 /\ (caseId = "partial" /\ pc \in {2, 3} => buffered = 2)
                 /\ (writeOffset > 0 => caseId = "writeoffset")
                 /\ (caseId = "writeoffset" =>
                      lastActivity = CASE writeOffset = 0 -> 0 [] writeOffset = 2 -> 4
                                      [] writeOffset = 5 -> 8 [] writeOffset = 9 -> 9)
                 /\ (reply = "Written" => writeOffset = 9 /\ ~pending /\ effects = "abcdefghi")
                 /\ (caseId = "writeoffset" /\ pc = 2 => writeOffset = 0 /\ pending /\ writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 3 => writeOffset = 0 /\ pending /\ ~writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 4 => writeOffset = 0 /\ pending /\ writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 5 => writeOffset = 2 /\ pending /\ writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 6 => writeOffset = 2 /\ pending /\ writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 7 => writeOffset = 2 /\ pending /\ ~writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 8 => writeOffset = 2 /\ pending /\ writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 9 => writeOffset = 5 /\ pending /\ writeReady)
                 /\ (caseId = "writeoffset" /\ pc = 10 => writeOffset = 9 /\ ~pending /\ writeReady /\ effects = "abcdefghi")
                 /\ (caseId = "writeoffset" /\ pc = 11 => reply = "Written" /\ readReady /\ ~writeReady)
                 /\ (reply = "HealthyTwice" => caseId = "ordered" /\ pc = 3 /\ effects = "H41,H42")
                 /\ (caseId = "badmagic" /\ pc = 2 => ~alive)

FiniteProgress == <> (pc = PlanLength + 1)
====
