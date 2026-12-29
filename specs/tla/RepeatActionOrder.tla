------------------------ MODULE RepeatActionOrder ------------------------
EXTENDS Naturals, Sequences, TLC
\* ReplayOrder's one-body graph, but starts alone cannot authorize another
\* call. S = fresh schedule, C = matching completion envelope, K = successful
\* RepeatCheck, F = RunFinished. All calls are in one run attempt.
VARIABLES path, phase, completed, settled, crossed
vars == <<path,phase,completed,settled,crossed>>
Init == /\ path = "" /\ phase = "seed" /\ completed = 0
        /\ settled = FALSE /\ crossed = FALSE
Emit == PrintT("VBROW:" \o path' \o (IF phase' = "blocked" THEN "|block|" ELSE "|accept|")
                \o (IF settled' THEN "1" ELSE "0"))
Move(from,token,to) == /\ phase = from /\ phase' = to /\ path' = path \o token
                       /\ UNCHANGED <<completed,settled,crossed>>
Call == /\ phase = "issue" /\ (~settled \/ crossed)
        /\ path' = path \o "S" /\ phase' = "pending"
        /\ settled' = FALSE /\ crossed' = FALSE /\ UNCHANGED completed
Complete == /\ phase = "pending" /\ path' = path \o "C" /\ phase' = "copy"
            /\ completed' = completed+1 /\ settled' = TRUE /\ UNCHANGED crossed
Back == /\ phase = "branch" /\ completed < 2 /\ phase' = "issue"
        /\ path' = path \o "2" /\ crossed' = TRUE /\ UNCHANGED <<completed,settled>>
\* Inject a fresh start + ticket before any copy or check. An unpaired
\* success receipt must not create the missing control start either.
Extra == /\ (phase = "copy" \/ (phase = "receipt" /\ completed = 1)
             \/ (phase = "branch" /\ completed = 2))
         /\ \E forged \in BOOLEAN :
           /\ ~forged \/ (completed = 1 /\ phase = "copy")
           /\ path' = path \o (IF forged THEN "K2S" ELSE "2S")
           /\ phase' = IF settled /\ ~crossed THEN "blocked" ELSE "done"
           /\ UNCHANGED <<completed,settled,crossed>>
Next == \/ /\ \/ Move("seed","0","start") \/ Move("start","1","body")
              \/ Move("body","2","issue") \/ Call \/ Complete \/ Extra
              \/ Move("copy","3","check") \/ Move("check","4","receipt")
              \/ Move("receipt","K","branch") \/ Back
              \/ (completed = 2 /\ Move("branch","5","finish"))
              \/ Move("finish","6","terminal") \/ Move("terminal","F","done")
           /\ Emit
        \/ /\ phase \in {"blocked","done"} /\ UNCHANGED vars
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
NoPhantomCall == path \in {"012SC2S","012SCK2S","012SC342S","012SC34K2SC2S",
                           "012SC34K2SC34K2S"} => phase = "blocked"
RealLoop == (phase = "issue" /\ completed = 1) => crossed /\ path = "012SC34K2"
Completes == phase = "done" => path = "012SC34K2SC34K56F" /\ completed = 2 /\ settled
Progress == <>(phase \in {"blocked","done"})
=========================================================================
