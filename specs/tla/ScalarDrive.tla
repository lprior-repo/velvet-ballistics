---- MODULE ScalarDrive ----
EXTENDS Naturals, Sequences, TLC

CONSTANT Cases
VARIABLES case, done, budget, pc, executed, states, slots, taints, events, signal
vars == <<case, done, budget, pc, executed, states, slots, taints, events, signal>>
BaseCases == {"ChooseBoth", "ChooseOtherwise", "ChooseNonBool", "ChooseSlotMissing", "ChooseSlotNonBool", "FinishMissing", "DivideByZero", "Nop", "SetConst", "Copy", "CopyMissing", "EvalExpr", "BuildObject", "BuildList", "ChooseTrue", "ChooseFalse", "ChooseSlotTrue", "ChooseSlotFalse", "Jump", "Finish"}
StoreCases == {"BuildListCapacity", "BuildListCapacityExact", "BuildObjectCapacity", "BuildObjectCapacityExact"}
EvidenceCases == {"EvidenceZero", "EvidenceCapacity", "EvidenceCapacityBelow", "EvidenceCapacityExact"}
AllCases == BaseCases \cup StoreCases \cup EvidenceCases \cup {"BudgetZero", "BudgetExact"}

ExprChoices == {"ChooseTrue", "ChooseFalse", "ChooseBoth", "ChooseOtherwise", "ChooseNonBool"}
SlotChoices == {"ChooseSlotTrue", "ChooseSlotFalse", "ChooseSlotMissing", "ChooseSlotNonBool"}
Kind(c) == CASE c \in ExprChoices -> "Choose"
    [] c = "DivideByZero" -> "EvalExpr"
    [] c = "FinishMissing" -> "Finish"
    [] c \in SlotChoices -> "ChooseSlot"
    [] c \in {"BuildObjectCapacity", "BuildObjectCapacityExact"} -> "BuildObject"
    [] c \in {"BuildListCapacity", "BuildListCapacityExact"} -> "BuildList"
    [] c \in EvidenceCases -> "SetConst"
    [] c \in {"BudgetZero", "BudgetExact"} -> "Nop"
    [] c = "CopyMissing" -> "Copy"
    [] OTHER -> c
InputSlots(c) == CASE c \in {"SetConst", "EvidenceCapacity", "EvidenceCapacityBelow", "EvidenceCapacityExact", "EvalExpr", "CopyMissing"} -> <<"-", "-", "-", "-">>
    [] c = "Copy" -> <<"99", "-", "-", "-">>
    [] c \in {"BuildObject", "BuildObjectCapacity", "BuildObjectCapacityExact"} -> <<"11", "-", "-", "-">>
    [] c \in {"BuildList", "BuildListCapacity", "BuildListCapacityExact"} -> <<"11", "22", "-", "-">>
    [] c = "ChooseSlotNonBool" \/ c \in ExprChoices -> <<"7", "-", "-", "-">>
    [] c = "ChooseSlotTrue" -> <<"true", "-", "-", "-">>
    [] c = "ChooseSlotFalse" -> <<"false", "-", "-", "-">>
    [] c = "Finish" -> <<"true", "-", "-", "-">>
    [] c \in {"Nop", "Jump", "BudgetZero", "BudgetExact"} -> <<"7", "-", "-", "-">>
    [] OTHER -> <<"-", "-", "-", "-">>
InputTaints(c) == CASE c = "Copy" -> <<"S", "-", "-", "-">>
    [] c \in {"BuildObject", "BuildObjectCapacity", "BuildObjectCapacityExact"} -> <<"S", "-", "-", "-">>
    [] c \in {"BuildList", "BuildListCapacity", "BuildListCapacityExact"} -> <<"S", "C", "-", "-">>
    [] c \in ExprChoices \/ c \in {"ChooseSlotNonBool", "ChooseSlotTrue", "ChooseSlotFalse", "Finish", "Nop", "Jump", "BudgetZero", "BudgetExact"} -> <<"C", "-", "-", "-">>
    [] OTHER -> <<"-", "-", "-", "-">>
InputStates(c) == IF c \in ExprChoices \cup SlotChoices THEN <<"P", "P", "P">> ELSE IF Kind(c) = "Finish" THEN <<"P", "-", "-">> ELSE <<"P", "P", "-">>
Target(c) == CASE c \in {"ChooseFalse", "ChooseSlotFalse"} -> 2
    [] Kind(c) = "Finish" -> 0
    [] OTHER -> 1
HasOutput(c) == c \in EvidenceCases \/ c \in {"SetConst", "Copy", "EvalExpr", "BuildObject", "BuildList", "BuildObjectCapacityExact", "BuildListCapacityExact"}
OutputIndex(c) == CASE c \in EvidenceCases \/ c = "SetConst" -> 1
    [] c \in {"Copy", "EvalExpr"} -> 2
    [] c \in {"BuildObject", "BuildObjectCapacityExact", "BuildList", "BuildListCapacityExact"} -> 3
OutputValue(c) == CASE c \in EvidenceCases \/ c = "SetConst" -> "42"
    [] c = "Copy" -> "99"
    [] c = "EvalExpr" -> "42"
    [] c \in {"BuildObject", "BuildObjectCapacityExact"} -> "O0"
    [] c = "BuildList" -> "L0"
    [] c = "BuildListCapacityExact" -> "L1"
OutputTaint(c) == IF c = "Copy" THEN "S" ELSE IF c \in {"BuildObject", "BuildObjectCapacityExact", "BuildList", "BuildListCapacityExact"} THEN "S" ELSE "C"
ArenaLimit(c) == CASE c = "BuildListCapacity" -> 1
    [] c = "BuildListCapacityExact" -> 2
    [] c = "BuildObjectCapacity" -> 1
    [] c = "BuildObjectCapacityExact" -> 3
    [] OTHER -> 0
ArenaUsed(c) == CASE c = "BuildListCapacity" -> 1
    [] c = "BuildListCapacityExact" -> 1
    [] c = "BuildObjectCapacity" -> 1
    [] c = "BuildObjectCapacityExact" -> 2
    [] c = "BuildObject" -> 1
    [] OTHER -> 0
ArenaNeed(c) == IF c \in {"BuildObject", "BuildObjectCapacity", "BuildObjectCapacityExact", "BuildList", "BuildListCapacity", "BuildListCapacityExact"} THEN 1 ELSE 0
Failure(c) == CASE c \in {"CopyMissing", "ChooseSlotMissing", "FinishMissing"} -> "MissingSlot0"
    [] c \in {"ChooseNonBool", "ChooseSlotNonBool"} -> "NonBoolean"
    [] c = "DivideByZero" -> "DivisionByZero"
    [] c \in StoreCases /\ ArenaUsed(c) + ArenaNeed(c) > ArenaLimit(c) -> "ArenaFull"
    [] OTHER -> "-"
Failed(c) == Failure(c) # "-"
EvidenceCap(c) == CASE c = "EvidenceZero" -> 0
    [] c = "EvidenceCapacity" -> 1
    [] c = "EvidenceCapacityBelow" -> 2
    [] c = "EvidenceCapacityExact" -> 3
    [] OTHER -> 32
EvidenceError(c) == HasOutput(c) /\ EvidenceCap(c) < 3
Refused(c) == EvidenceCap(c) = 0
EvidenceFailure(c) == CASE EvidenceCap(c) = 0 -> "StartFull" [] EvidenceCap(c) = 1 -> "WriteFull" [] EvidenceCap(c) = 2 -> "SuccessFull"
Payload(c) == IF c \in {"BuildObject", "BuildObjectCapacityExact"} THEN "O[key@S=11]" ELSE IF c \in {"BuildList", "BuildListCapacityExact"} THEN "L[11@S,22@C]" ELSE "-"
StateCode(s) == s[1] \o s[2] \o s[3]

Init ==
    /\ Cases = AllCases
    /\ case \in Cases /\ done = FALSE
    /\ budget = IF case = "BudgetZero" THEN 0 ELSE 1
    /\ pc = 0 /\ executed = 0 /\ states = InputStates(case)
    /\ slots = InputSlots(case) /\ taints = InputTaints(case) /\ events = "-" /\ signal = "-"

Transition ==
    /\ ~done /\ (budget > 0 \/ case = "BudgetZero")
    /\ UNCHANGED case
    /\ done' = IF case = "BudgetExact" /\ pc = 0 THEN FALSE ELSE TRUE
    /\ budget' = IF budget = 0 THEN 0 ELSE budget - 1
    /\ pc' = IF budget = 0 \/ Refused(case) \/ Failed(case) \/ case = "Finish" THEN pc ELSE IF case = "BudgetExact" THEN 1 ELSE Target(case)
    /\ executed' = IF budget = 0 \/ Refused(case) \/ Failed(case) THEN executed ELSE executed + 1
    /\ states' = IF budget = 0 \/ Refused(case) THEN states ELSE [states EXCEPT ![pc+1] = IF Failed(case) THEN "F" ELSE "S"]
    /\ slots' = IF budget > 0 /\ ~Refused(case) /\ HasOutput(case) /\ ~Failed(case) THEN [slots EXCEPT ![OutputIndex(case)] = OutputValue(case)] ELSE slots
    /\ taints' = IF budget > 0 /\ ~Refused(case) /\ HasOutput(case) /\ ~Failed(case) THEN [taints EXCEPT ![OutputIndex(case)] = OutputTaint(case)] ELSE taints
    /\ events' = IF budget = 0 \/ Refused(case) THEN events ELSE IF pc = 1 THEN "B1,Y1:-" ELSE IF Failed(case) \/ (EvidenceError(case) /\ EvidenceCap(case) = 1) THEN "B0" ELSE IF EvidenceError(case) /\ EvidenceCap(case) = 2 THEN "B0,W" \o ToString(OutputIndex(case) - 1) \o "=" \o OutputValue(case) \o "@" \o OutputTaint(case) ELSE "B0" \o (IF HasOutput(case) THEN ",W" \o ToString(OutputIndex(case) - 1) \o "=" \o OutputValue(case) \o "@" \o OutputTaint(case) ELSE "") \o ",Y0:" \o (IF HasOutput(case) THEN ToString(OutputIndex(case) - 1) ELSE "-")
    /\ signal' = IF budget = 0 THEN "StepBudgetExhausted" ELSE IF Failed(case) THEN Failure(case) ELSE IF EvidenceError(case) THEN EvidenceFailure(case) ELSE IF case = "Finish" \/ (case = "BudgetExact" /\ pc = 1) THEN "Finished" ELSE "StepBudgetExhausted"
    /\ PrintT("VBROW:" \o (IF pc = 1 THEN "Finish" ELSE Kind(case)) \o "|" \o (IF ~done' THEN "BudgetPrefix" ELSE case) \o "|" \o ToString(pc') \o "|" \o ToString(executed') \o "|" \o ToString(budget') \o "|" \o signal' \o "|" \o StateCode(states') \o "|" \o slots'[1] \o ";" \o slots'[2] \o ";" \o slots'[3] \o ";" \o slots'[4] \o "|" \o taints'[1] \o ";" \o taints'[2] \o ";" \o taints'[3] \o ";" \o taints'[4] \o "|" \o events' \o "|" \o Payload(case))

Refill ==
    /\ ~done /\ case = "BudgetExact" /\ pc = 1 /\ budget = 0 /\ budget' = 1
    /\ UNCHANGED <<case, done, pc, executed, states, slots, taints, events, signal>>
Next == Refill \/ Transition \/ (done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Transition) /\ WF_vars(Refill)
TypeOK ==
    /\ case \in Cases /\ done \in BOOLEAN /\ budget \in 0..2 /\ pc \in 0..2 /\ executed \in 0..2 /\ Len(states) = 3 /\ Len(slots) = 4 /\ Len(taints) = 4 /\ signal \in {"-", "MissingSlot0", "NonBoolean", "DivisionByZero", "ArenaFull", "StartFull", "WriteFull", "SuccessFull", "Finished", "StepBudgetExhausted"}
NoOverspend == executed + budget <= (IF case = "BudgetExact" THEN 2 ELSE 1)
NoPublicationOnFailure == Failed(case) => slots = InputSlots(case) /\ taints = InputTaints(case)
NoStartOnRefusal == Refused(case) => pc = 0 /\ executed = 0 /\ states = InputStates(case) /\ slots = InputSlots(case) /\ events = "-"
Progress == <>done
====