---- MODULE AskCommit ----
EXTENDS Naturals, Sequences, TLC
VARIABLES channel, fault, phase, pending, timer, completed, journal
vars == <<channel, fault, phase, pending, timer, completed, journal>>
Faults == {"Batch0", "Batch1", "Batch2", "WrongRun", "WrongStep", "WrongResume", "OutsideResume", "WrongAnswer", "OutsideAnswer", "WrongTicketSlot", "Stale", "StaleSecret", "Secret", "Oversize", "SecretOversize", "StaleOversize"}
Batch == <<"W2=77", "A2", "Y2:2">>
Resume == <<"B3", "Y3:0", "B4", "Y4:0", "Done2">>
Commit == Batch \o Resume
Init == /\ channel \in {"Direct", "Ipc"} /\ fault \in Faults /\ phase = 0
        /\ pending = TRUE /\ timer = TRUE /\ completed = 0 /\ journal = <<>>
Request == IF phase = 0 THEN fault ELSE "Valid"
Active == pending /\ Request # "WrongRun"
Invalid == {"WrongStep", "WrongResume", "WrongAnswer", "WrongTicketSlot", "OutsideResume", "OutsideAnswer", "Stale", "StaleSecret", "StaleOversize"}
Owns == Active /\ timer /\ Request \notin Invalid
Result == IF channel = "Ipc" /\ ~Owns THEN "Ok"
          ELSE IF ~Active THEN "NotFound"
          ELSE IF Request \in {"Secret", "SecretOversize", "StaleSecret"} THEN "Secret"
          ELSE IF Request \in {"Oversize", "StaleOversize"} THEN "TooLarge"
          ELSE IF Request \in {"OutsideResume", "OutsideAnswer"} THEN "NotFound"
          ELSE IF ~Owns THEN "Invalid"
          ELSE IF Request \in {"Batch0", "Batch1", "Batch2"} THEN "AppendFailed" ELSE "Ok"
Apply == Owns /\ Result = "Ok"
Effect(i) == IF Apply THEN Commit[i] ELSE "-"
Deliver == /\ phase < 3 /\ phase' = phase + 1 /\ UNCHANGED <<channel, fault>>
           /\ pending' = IF Apply THEN FALSE ELSE pending
           /\ timer' = IF Apply THEN FALSE ELSE timer
           /\ completed' = IF Apply THEN completed + 1 ELSE completed
           /\ journal' = IF Apply THEN journal \o Commit ELSE journal
           /\ PrintT("VBROW:" \o channel \o "|" \o fault \o "|" \o ToString(phase) \o "|" \o Result
               \o "|" \o ToString(pending') \o "|" \o ToString(timer') \o "|" \o ToString(completed')
               \o "|" \o Effect(1) \o "," \o Effect(2) \o "," \o Effect(3) \o "," \o Effect(4)
               \o "," \o Effect(5) \o "," \o Effect(6) \o "," \o Effect(7) \o "," \o Effect(8))
Next == Deliver \/ (phase = 3 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Deliver)
TypeOK == /\ phase \in 0..3 /\ pending \in BOOLEAN /\ timer \in BOOLEAN /\ completed \in 0..1
Atomic == /\ pending = timer /\ pending = (completed = 0) /\ journal = (IF pending THEN <<>> ELSE Commit)
NoEarlyCommit == pending = (phase < 2)
Progress == <>(phase = 3 /\ completed = 1)
====
