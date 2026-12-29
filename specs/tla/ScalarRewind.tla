---- MODULE ScalarRewind ----
EXTENDS Naturals, Sequences, TLC
\* A timed-out Ask has consumed one charge beyond the pre-Ask cut.
\* F fail, C checkpoint awaiting evidence, P preloaded checkpoint,
\* G grant, A/W/E/V/L forged attempt/step/executed/store/action ledger,
\* S start successor, R repeat attempt, J jump ahead. Errors end a trace.
CONSTANT Bypass
VARIABLES path, phase, attempt, charge, result
vars == <<path, phase, attempt, charge, result>>
Init == /\ path = "" /\ phase = "Timeout" /\ attempt = 1
        /\ charge = 1 /\ result = "Ok"
Choices == CASE phase = "Timeout" -> {"F"}
             [] phase = "Failed" -> {"C","P","G","S"}
             [] phase = "Pending" -> {"G","A","W","E","V","L","S"}
             [] phase = "Granted" -> {"S","R","J","G"}
             [] OTHER -> {}
Step(e) ==
    /\ result = "Ok"
    /\ path' = path \o e
    /\ LET issue == e = "P" \/ (phase = "Pending" /\ e = "G")
           resume == e = "S" /\ (phase = "Granted" \/ (Bypass /\ phase = "Pending"))
       IN /\ phase' = CASE issue -> "Granted" [] resume -> "Running"
                         [] e \in {"F","A","W","E","V","L"} -> "Failed" [] e = "C" -> "Pending" [] OTHER -> phase
          /\ attempt' = IF resume THEN attempt+1 ELSE attempt
          /\ charge' = IF issue THEN charge-1 ELSE IF resume THEN charge+1 ELSE charge
          /\ result' = CASE issue \/ resume \/ e \in {"F","C"} -> "Ok"
                          [] e = "G" -> "Absent"
                          [] e \in {"A","W","E","V","L"} -> "Mismatch"
                          [] phase = "Pending" -> "Missing" [] OTHER -> "Authority"
Next == \E e \in Choices : Step(e)
Spec == Init /\ [][Next]_vars
ProvenStart == attempt = 2 => path \in {"FPS","FCGS"}
OneCharge == charge = IF phase = "Granted" THEN 0 ELSE 1
Export == path = "" \/ PrintT("VBROW:" \o path \o "|" \o phase \o "|" \o ToString(attempt)
           \o "|" \o ToString(charge) \o "|" \o result)
====
