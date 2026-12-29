---- MODULE CoreSignal ----
EXTENDS Naturals, Sequences, TLC
VARIABLES path, pc, executed, first, last, done, probed
vars == <<path, pc, executed, first, last, done, probed>>
FinishPaths == {"FinishClean", "FinishSecret", "FinishMissing"}
Init == /\ path \in FinishPaths \cup {"Ask", "Wait", "Do"}
        /\ pc = 0 /\ executed = 0 /\ first = "Pending" /\ last = (IF path \in FinishPaths \cup {"Do"} THEN "Pending" ELSE "-") /\ done = FALSE /\ probed = FALSE
Signal == CASE path = "Ask" -> "AwaitingAsk"
            [] path = "Do" -> "AwaitingAction"
            [] path = "Wait" -> "AwaitingWait"
            [] pc = 0 -> "Continue"
            [] path = "FinishMissing" -> "Missing0"
            [] path = "FinishSecret" -> "Finished77Secret"
            [] OTHER -> "Finished77Clean"
Mark == CASE Signal = "AwaitingWait" -> "Waiting"
          [] Signal = "AwaitingAsk" -> "Asking"
          [] Signal = "AwaitingAction" -> "Running"
          [] Signal = "Missing0" -> "Failed"
          [] OTHER -> "Succeeded"
Emit(turn, result) == PrintT("VBROW:" \o path \o "|" \o ToString(turn) \o "|" \o ToString(pc) \o "|" \o result \o "|" \o ToString(pc')
                       \o "|" \o ToString(executed') \o "|" \o first' \o "|" \o last')
Step == /\ ~done /\ UNCHANGED <<path, probed>>
        /\ done' = (Signal # "Continue")
        /\ pc' = IF Signal = "Continue" THEN 1 ELSE pc
        /\ executed' = IF Mark = "Succeeded" THEN executed + 1 ELSE executed
        /\ first' = IF pc = 0 THEN Mark ELSE first
        /\ last' = IF pc = 1 THEN Mark ELSE last
        /\ Emit(pc, Signal)
Probe == /\ done /\ ~probed /\ probed' = TRUE
         /\ UNCHANGED <<path, pc, executed, first, last, done>>
         /\ Emit(pc + 1, IF last \in {"Succeeded", "Failed"} THEN "Invalid" ELSE Signal)
Next == Step \/ Probe \/ (probed /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step) /\ WF_vars(Probe)
Shape == /\ pc \in 0..1 /\ executed \in 0..2 /\ done \in BOOLEAN
         /\ (pc = 1 <=> first = "Succeeded")
         /\ (executed = 2 <=> last = "Succeeded")
         /\ (last = "Failed" => path = "FinishMissing" /\ executed = 1)
         /\ (path = "Do" => last = "Pending")
         /\ (probed => done)
Progress == <>probed
====
