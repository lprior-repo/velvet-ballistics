---- MODULE ServerExit ----
EXTENDS Naturals, Sequences, TLC

(* One shard. A queued cancellation has already received AcceptedRun.
   Fatal: the preceding duplicate submission fails the service tick.
   Fault: an unknown kill fails the drain before it reaches the cancel.
   Model the CLI's one attempt, not the operator retries of ShutdownDrain. *)
VARIABLES trigger, fault, phase, queue, attempts, persisted, result
vars == <<trigger, fault, phase, queue, attempts, persisted, result>>
Init == /\ trigger \in {"Fatal", "Signal"} /\ fault \in 0..1
        /\ queue = (IF trigger = "Fatal" THEN <<"Duplicate">> ELSE <<>>)
                   \o (IF fault = 1 THEN <<"Missing">> ELSE <<>>) \o <<"Cancel">>
        /\ phase = "Serving" /\ attempts = 0 /\ persisted = 0 /\ result = "Pending"
Stop == /\ phase = "Serving" /\ phase' = "Stopping"
        /\ queue' = IF trigger = "Fatal" THEN Tail(queue) ELSE queue
        /\ UNCHANGED <<trigger, fault, attempts, persisted, result>>
Attempt == /\ phase = "Stopping" /\ phase' = "Draining"
           /\ attempts' = attempts + 1
           /\ UNCHANGED <<trigger, fault, queue, persisted, result>>
Finish == /\ phase = "Draining" /\ phase' = "Done"
          /\ queue' = Tail(queue)
          /\ persisted' = IF Head(queue) = "Cancel" THEN 1 ELSE 0
          /\ result' = IF trigger = "Fatal" THEN "Duplicate"
                       ELSE IF Head(queue) = "Missing" THEN "Missing" ELSE "Success"
          /\ UNCHANGED <<trigger, fault, attempts>>
          /\ PrintT("VBROW:" \o trigger \o "|" \o ToString(fault) \o "|" \o ToString(attempts)
                    \o "|" \o result' \o "|" \o ToString(Len(queue')) \o "|" \o ToString(persisted'))
Advance == Stop \/ Attempt \/ Finish
Next == Advance \/ (phase = "Done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)
OneAttempt == attempts = IF phase \in {"Draining", "Done"} THEN 1 ELSE 0
Custody == /\ persisted + Len(SelectSeq(queue, LAMBDA item: item = "Cancel")) = 1
           /\ (phase = "Done" => Len(queue) = fault)
Precedence == phase = "Done" =>
                CASE trigger = "Fatal" -> result = "Duplicate"
                  [] trigger = "Signal" /\ fault = 1 -> result = "Missing"
                  [] OTHER -> result = "Success"
Terminates == <>(phase = "Done")
====
