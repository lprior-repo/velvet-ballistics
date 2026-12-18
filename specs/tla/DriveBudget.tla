---- MODULE DriveBudget ----
EXTENDS Naturals, TLC, Sequences

VARIABLES mode, input, remaining, used, turn
vars == <<mode, input, remaining, used, turn>>
Max == 10000
Initial == IF mode = "Construct" /\ input > Max THEN Max ELSE input
Init == /\ mode \in {"Construct", "Raw"} /\ input \in {0,1,2,9999,Max,Max+1}
        /\ remaining = Initial /\ used = 0 /\ turn = 0
Result == CASE remaining > Max -> "Overflow" [] remaining = 0 -> "Exhausted" [] OTHER -> "Taken"
Consume == /\ turn < 4 /\ turn' = turn + 1 /\ UNCHANGED <<mode,input>>
           /\ remaining' = IF Result = "Taken" THEN remaining - 1 ELSE remaining
           /\ used' = IF Result = "Taken" THEN used + 1 ELSE used
           /\ PrintT("VBROW:" \o mode \o "|" \o ToString(input) \o "|" \o ToString(turn)
                     \o "|" \o ToString(remaining) \o "|" \o Result \o "|" \o ToString(remaining'))
Next == Consume \/ (turn = 4 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Consume)
Accounting == /\ remaining + used = Initial /\ used \in 0..turn
              /\ (mode = "Construct" => remaining <= Max)
              /\ used = IF Initial > Max THEN 0 ELSE IF turn <= Initial THEN turn ELSE Initial
Progress == <>(turn = 4)
====
