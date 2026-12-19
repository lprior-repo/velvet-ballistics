---- MODULE FrameSlots ----
EXTENDS Naturals, Sequences, TLC

Cases == {"Refusals", "Writes"}
Values == {"Null", "Bool:false", "Bool:true", "I64:7", "I64:9", "Symbol:2"}
Taints == {"Clean", "DerivedFromSecret", "Secret", "Random", "TimeDependent"}
Empty == "Empty"

Programs == [
  Refusals |-> <<
    [op |-> "read_slot", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_taint", slot |-> 0, value |-> "-", taint |-> "Secret"],
    [op |-> "write_slot", slot |-> 2, value |-> "I64:7", taint |-> "-"],
    [op |-> "write_slot_with_taint", slot |-> 2, value |-> "Bool:false", taint |-> "Secret"],
    [op |-> "write_taint", slot |-> 2, value |-> "-", taint |-> "Secret"],
    [op |-> "read_slot", slot |-> 2, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 2, value |-> "-", taint |-> "-"],
    [op |-> "write_slot", slot |-> 1, value |-> "Null", taint |-> "-"],
    [op |-> "write_taint", slot |-> 1, value |-> "-", taint |-> "Secret"],
    [op |-> "read_slot", slot |-> 1, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 1, value |-> "-", taint |-> "-"],
    [op |-> "read_slot", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_taint", slot |-> 0, value |-> "-", taint |-> "Random"] >>,
  Writes |-> <<
    [op |-> "write_slot", slot |-> 0, value |-> "I64:7", taint |-> "-"],
    [op |-> "read_slot", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_slot_with_taint", slot |-> 1, value |-> "Bool:true", taint |-> "Secret"],
    [op |-> "read_slot", slot |-> 1, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 1, value |-> "-", taint |-> "-"],
    [op |-> "write_taint", slot |-> 0, value |-> "-", taint |-> "DerivedFromSecret"],
    [op |-> "read_taint", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_slot", slot |-> 0, value |-> "Null", taint |-> "-"],
    [op |-> "read_taint", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_slot_with_taint", slot |-> 0, value |-> "Symbol:2", taint |-> "Random"],
    [op |-> "write_taint", slot |-> 0, value |-> "-", taint |-> "TimeDependent"],
    [op |-> "read_slot", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_slot_with_taint", slot |-> 1, value |-> "I64:9", taint |-> "DerivedFromSecret"],
    [op |-> "write_taint", slot |-> 1, value |-> "-", taint |-> "Clean"],
    [op |-> "read_slot", slot |-> 1, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 1, value |-> "-", taint |-> "-"],
    [op |-> "read_slot", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "read_taint", slot |-> 0, value |-> "-", taint |-> "-"],
    [op |-> "write_taint", slot |-> 1, value |-> "-", taint |-> "Random"],
    [op |-> "read_taint", slot |-> 1, value |-> "-", taint |-> "-"] >>
]

VARIABLES caseId, turn, slots, taints, result, same, runId, pc, executed,
          stepCount, slotCount, maxInFlight, inFlight, states
vars == <<caseId, turn, slots, taints, result, same, runId, pc, executed,
          stepCount, slotCount, maxInFlight, inFlight, states>>

Init ==
  /\ caseId \in Cases
  /\ turn = 0
  /\ slots = [i \in 1..2 |-> Empty]
  /\ taints = [i \in 1..2 |-> "Clean"]
  /\ result = "Ok"
  /\ same = TRUE
  /\ runId = 1
  /\ pc = 0
  /\ executed = 0
  /\ stepCount = 1
  /\ slotCount = 2
  /\ maxInFlight = 65535
  /\ inFlight = 0
  /\ states = <<"Pending">>

Done == turn = Len(Programs[caseId])
InRange(slot) == slot \in 0..1
Disposition(action) ==
  CASE action.op = "write_slot" /\ InRange(action.slot) -> "Ok"
    [] action.op = "write_slot_with_taint" /\ InRange(action.slot) -> "Ok"
    [] action.op = "write_taint" /\ InRange(action.slot) /\ slots[action.slot + 1] # Empty -> "Ok"
    [] action.op = "read_slot" /\ InRange(action.slot) /\ slots[action.slot + 1] # Empty -> "OkValue:" \o slots[action.slot + 1]
    [] action.op = "read_taint" /\ InRange(action.slot) /\ slots[action.slot + 1] # Empty -> "OkTaint:" \o taints[action.slot + 1]
    [] action.slot \notin 0..1 -> "OutOfBounds:" \o ToString(action.slot)
    [] OTHER -> "Uninitialized:" \o ToString(action.slot)

NextSlots(action, disposition) ==
  CASE action.op = "write_slot" /\ disposition = "Ok" -> [slots EXCEPT ![action.slot + 1] = action.value]
    [] action.op = "write_slot_with_taint" /\ disposition = "Ok" -> [slots EXCEPT ![action.slot + 1] = action.value]
    [] OTHER -> slots
NextTaints(action, disposition) ==
  CASE action.op = "write_slot" /\ disposition = "Ok" -> [taints EXCEPT ![action.slot + 1] = "Clean"]
    [] action.op = "write_slot_with_taint" /\ disposition = "Ok" -> [taints EXCEPT ![action.slot + 1] = action.taint]
    [] action.op = "write_taint" /\ disposition = "Ok" -> [taints EXCEPT ![action.slot + 1] = action.taint]
    [] OTHER -> taints

TurnText(n) == IF n < 10 THEN "0" \o ToString(n) ELSE ToString(n)
SlotsText(cellValues) == cellValues[1] \o "," \o cellValues[2]
TaintsText(cellTaints) == cellTaints[1] \o "," \o cellTaints[2]
WrittenCount(cellValues) == (IF cellValues[1] = Empty THEN 0 ELSE 1) + (IF cellValues[2] = Empty THEN 0 ELSE 1)
Emit(action, disposition, nextSlots, nextTaints) ==
  PrintT("VBROW:" \o caseId \o "|" \o TurnText(turn') \o "|" \o action.op \o "|" \o ToString(action.slot)
    \o "|" \o action.value \o "|" \o action.taint \o "|" \o disposition
    \o "|" \o SlotsText(nextSlots) \o "|" \o TaintsText(nextTaints) \o "|" \o ToString(WrittenCount(nextSlots))
    \o "|" \o ToString(runId) \o "|" \o ToString(pc) \o "|" \o ToString(executed)
    \o "|" \o ToString(stepCount) \o "|" \o ToString(slotCount) \o "|" \o ToString(maxInFlight)
    \o "|" \o ToString(inFlight) \o "|" \o states[1] \o "|" \o (IF same' THEN "true" ELSE "false"))

Step ==
  /\ ~Done
  /\ LET action == Programs[caseId][turn + 1]
         disposition == Disposition(action)
         slotsNext == NextSlots(action, disposition)
         taintsNext == NextTaints(action, disposition)
     IN /\ turn' = turn + 1
        /\ slots' = slotsNext
        /\ taints' = taintsNext
        /\ result' = disposition
        /\ same' = ((slotsNext = slots) /\ (taintsNext = taints))
        /\ UNCHANGED <<caseId, runId, pc, executed, stepCount, slotCount,
                       maxInFlight, inFlight, states>>
        /\ Emit(action, disposition, slotsNext, taintsNext)
Next == Step \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)
Progress == <>Done

TypeOK ==
  /\ caseId \in Cases
  /\ turn \in 0..Len(Programs[caseId])
  /\ slots \in [1..2 -> Values \cup {Empty}]
  /\ taints \in [1..2 -> Taints]
  /\ result \in {"Ok", "OutOfBounds:2", "Uninitialized:0", "Uninitialized:1",
                  "OkValue:Null", "OkValue:Bool:false", "OkValue:Bool:true",
                  "OkValue:I64:7", "OkValue:I64:9", "OkValue:Symbol:2",
                  "OkTaint:Clean", "OkTaint:DerivedFromSecret", "OkTaint:Secret",
                  "OkTaint:Random", "OkTaint:TimeDependent"}
  /\ same \in BOOLEAN
  /\ runId = 1
  /\ pc = 0
  /\ executed = 0
  /\ stepCount = 1
  /\ slotCount = 2
  /\ maxInFlight = 65535
  /\ inFlight = 0
  /\ states = <<"Pending">>
Bounds == WrittenCount(slots) \in 0..2
CellTaintConsistency == \A i \in 1..2 : slots[i] = Empty => taints[i] = "Clean"
RefusalIdentity == result \in {"OutOfBounds:2", "Uninitialized:0", "Uninitialized:1"} => same

====
