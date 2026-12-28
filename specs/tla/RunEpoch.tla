---- MODULE RunEpoch ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* Which run attempt a row may belong to. A run starts in attempt 1. Attempt n+1
\* begins only after RunFailed of attempt n, directly followed by the checkpoint
\* that names n+1, and with a StepStarted. Retries of an action number their own
\* attempts, so a failed action says nothing about the run.
\* F RunFailed, K RetryCheckpoint, S StepStarted, W another row of that attempt,
\* A a failed action, R a row without an attempt.
Numbered == {"F", "K", "S", "W", "A"} \X (1..3)
Rows == Numbered \cup {<<"R", 0>>}
MaxLen == 8

VARIABLES hist, reader
vars == <<hist, reader>>

\* Recovery's fold: the attempt it is in, the one a checkpoint opened, and
\* whether the row before was the failure of the current attempt.
Fresh == [now |-> 1, open |-> 0, failed |-> FALSE, ok |-> TRUE]
Read(s, row) ==
    LET kind == row[1]
        n == row[2]
        ok == CASE kind \in {"A", "R"} -> TRUE
                [] kind = "K" -> s.failed /\ n = s.now + 1 /\ s.open = 0
                [] kind = "S" -> n = s.now \/ (s.open # 0 /\ n = s.open)
                [] OTHER -> n = s.now
        now == IF kind = "S" /\ ok THEN n ELSE s.now
    IN IF ~s.ok \/ ~ok THEN [s EXCEPT !.ok = FALSE]
       ELSE [now |-> now, ok |-> TRUE,
             open |-> IF kind = "K" THEN n ELSE IF now # s.now THEN 0 ELSE s.open,
             failed |-> kind = "F" /\ n = now]
Reads == reader.ok
\* A checkpoint whose attempt never started belongs to a run that is over.
Accepts == Reads /\ reader.open = 0

RECURSIVE Text(_)
Text(rows) == IF rows = <<>> THEN "" ELSE Head(rows)[1] \o ToString(Head(rows)[2]) \o Text(Tail(rows))
Emit == PrintT("VBROW:" \o Text(hist') \o "|" \o (IF Accepts' THEN "1" ELSE "0"))

\* Two operator retries, with and without rows in between.
Schedules == {<<<<"S", 1>>, <<"F", 1>>, <<"K", 2>>, <<"S", 2>>, <<"F", 2>>, <<"K", 3>>, <<"S", 3>>, <<"W", 3>>>>,
              <<<<"S", 1>>, <<"A", 3>>, <<"F", 1>>, <<"K", 2>>, <<"R", 0>>, <<"S", 2>>, <<"W", 2>>, <<"F", 2>>>>}
Begins(rows, schedule) == Len(rows) <= Len(schedule) /\ rows = SubSeq(schedule, 1, Len(rows))
OnSchedule == \E s \in Schedules : Begins(hist, s)

Init == hist = <<>> /\ reader = Fresh
Extend == \E row \in Rows :
             /\ Reads /\ (Len(hist) < 3 \/ (OnSchedule /\ Len(hist) < MaxLen))
             /\ hist' = Append(hist, row) /\ reader' = Read(reader, row) /\ Emit
Next == Extend \/ (~ENABLED Extend /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

TypeOK == hist \in Seq(Rows) /\ Len(hist) <= MaxLen
SchedulesAreRead == OnSchedule => Reads
\* Said over positions: a row of attempt n > 1 has, before it, the failure of
\* n-1 with the checkpoint for n right behind, and a start of attempt n unless
\* it is that start.
EveryAttemptIsEarned ==
    Reads => \A i \in DOMAIN hist : hist[i][1] \in {"F", "S", "W"} /\ hist[i][2] > 1 =>
        LET n == hist[i][2] IN
        /\ \E j \in 1..(i - 2) : hist[j] = <<"F", n - 1>> /\ hist[j + 1] = <<"K", n>>
        /\ hist[i][1] = "S" \/ \E j \in 1..(i - 1) : hist[j] = <<"S", n>>
AttemptsNeverFall ==
    Reads => \A i, j \in DOMAIN hist :
        i < j /\ hist[i][1] \in {"F", "S", "W"} /\ hist[j][1] \in {"F", "S", "W"} => hist[i][2] <= hist[j][2]
====
