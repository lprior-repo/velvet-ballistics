--------------------------- MODULE RecoveryFold ---------------------------
EXTENDS Naturals, Sequences, TLC
\* P consumes a nonempty journal segment through the next live pause.
\* R restores the current image, D repeats the previous row, F drains to end.
VARIABLES path, cursor, applied, restored, refused, damaged, over
vars == <<path, cursor, applied, restored, refused, damaged, over>>
Init == /\ path = "" /\ cursor = 0 /\ applied = 0
        /\ restored = FALSE /\ refused = FALSE /\ damaged = FALSE /\ over = FALSE
Advance == /\ cursor < 2
           /\ path' = path \o "P" /\ cursor' = cursor + 1
           /\ applied' = IF refused THEN applied ELSE applied + 1
           /\ restored' = FALSE
           /\ UNCHANGED <<refused, damaged, over>>
Restore == /\ cursor > 0 /\ ~restored /\ ~refused
           /\ path' = path \o "R" /\ restored' = TRUE
           /\ applied' = cursor
           /\ UNCHANGED <<cursor, refused, damaged, over>>
Duplicate == /\ cursor > 0 /\ ~damaged
             /\ path' = path \o "D" /\ damaged' = TRUE /\ refused' = TRUE
             /\ UNCHANGED <<cursor, applied, restored, over>>
Finish == /\ cursor > 0 /\ path' = path \o "F" /\ over' = TRUE
          /\ UNCHANGED <<cursor, applied, restored, refused, damaged>>
Next == IF over THEN UNCHANGED vars ELSE Advance \/ Restore \/ Duplicate \/ Finish
Spec == Init /\ [][Next]_vars
Publish == applied > 0 /\ ~refused /\ ~over
StickyRefusal == damaged = refused
ExactPosition == ~damaged => applied = cursor
OnlyLivePause == Publish = (cursor > 0 /\ ~damaged /\ ~over)
Result == IF refused THEN "Refused" ELSE IF Publish THEN "Image" ELSE "Over"
Emit == path = "" \/ PrintT("VBROW:" \o path \o "|" \o ToString(applied) \o "|" \o Result)
=============================================================================
