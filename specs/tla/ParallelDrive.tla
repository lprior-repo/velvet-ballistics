---- MODULE ParallelDrive ----
EXTENDS Naturals, Sequences, TLC

Cases == {"legacy", "foreach", "together", "first", "fallback", "all_failed", "budget"}
VARIABLES scenario, pc, turn, steps, slots, aggregate, completed, flight, executed, outcome
vars == <<scenario, pc, turn, steps, slots, aggregate, completed, flight, executed, outcome>>
Legacy == scenario = "legacy"
Each == scenario = "foreach"
Race == scenario \in {"first", "fallback", "all_failed"}
Join == IF Each THEN 3 ELSE 5
Width == IF Each THEN 4 ELSE 3
Input == IF Each THEN <<"L0", "-", "-", "-">> ELSE <<"-", "-", "-">>
Body(i) == CASE Legacy -> <<"TogetherStart", "TogetherBranch", "SetConst", "TogetherBranch", "SetConst", "TogetherJoin", "Finish">>[i+1]
    [] Each -> <<"ForEachConcurrentStart", "Copy", "ConcurrentLaneEnd", "ConcurrentGroupJoin", "Finish">>[i+1]
    [] i = 0 -> IF Race THEN "FirstSuccessStart" ELSE "TogetherConcurrentStart"
    [] i = 1 /\ scenario \in {"fallback", "all_failed"} -> "EvalExpr"
    [] i = 3 /\ scenario = "all_failed" -> "EvalExpr"
    [] OTHER -> <<"-", "SetConst", "ConcurrentLaneEnd", "SetConst", "ConcurrentLaneEnd", "ConcurrentGroupJoin", "Finish">>[i+1]
Kind == Body(pc)
RECURSIVE JoinWith(_, _)
JoinWith(xs, sep) == IF Len(xs) = 1 THEN Head(xs) ELSE Head(xs) \o sep \o JoinWith(Tail(xs), sep)
Taints(xs) == [i \in 1..Len(xs) |-> IF xs[i] = "-" THEN "-" ELSE "C"]
Begin == "B" \o ToString(pc)
Success(output) == ",Y" \o ToString(pc) \o ":" \o output
Write(i, value) == ",W" \o ToString(i) \o "=" \o value \o "@C" \o Success(ToString(i))
Init ==
    /\ scenario \in Cases /\ pc = 0 /\ turn = 0
    /\ steps = [i \in 1..(Join+2) |-> "P"] /\ slots = Input
    /\ aggregate = "-" /\ completed = 0 /\ flight = 0 /\ executed = 0 /\ outcome = "cut"

Advance(dest, state, nextSlots, payload, count, active, charge, result, effects) ==
    /\ UNCHANGED scenario /\ turn' = turn + 1 /\ pc' = dest /\ steps' = state
    /\ slots' = nextSlots /\ aggregate' = payload /\ completed' = count
    /\ flight' = active /\ executed' = executed + charge /\ outcome' = result
    /\ PrintT("VBROW:" \o Kind \o "|" \o scenario \o "|" \o ToString(turn) \o "|" \o ToString(pc)
        \o "|" \o ToString(pc') \o "|" \o ToString(executed') \o "|" \o ToString(flight')
        \o "|" \o JoinWith(steps', "") \o "|" \o JoinWith(slots', ";") \o "|" \o JoinWith(Taints(slots'), ";")
        \o "|" \o aggregate' \o "|" \o outcome' \o "|" \o effects)
Ok == [steps EXCEPT ![pc+1] = "S"]
LegacyStep ==
    /\ Legacy /\ pc < 6
    /\ CASE pc = 0 -> Advance(1, Ok, [slots EXCEPT ![1] = "L0"], "[]", 0, 2, 1, "cut", Begin \o Write(0, "L0"))
         [] pc = 1 -> Advance(2, Ok, slots, aggregate, 0, 2, 1, "cut", Begin \o Success("-"))
         [] pc = 3 -> Advance(4, Ok, [slots EXCEPT ![1] = "L1"], "[7]", 1, 2, 1, "cut", Begin \o Write(1, slots[2]))
         [] pc = 5 -> Advance(6, Ok, [slots EXCEPT ![1] = "L2", ![3] = "L2"], "[7,9]", 2, 0, 1, "cut", Begin \o Write(2, "L2"))
         [] OTHER -> LET idx == IF pc = 2 THEN 1 ELSE 2
                         value == IF idx = 1 THEN "7" ELSE "9"
                     IN Advance(pc+1, Ok, [slots EXCEPT ![idx+1] = value], aggregate, completed, 2, 1, "cut", Begin \o Write(idx, value))
EachStep ==
    /\ Each /\ pc < Join
    /\ CASE pc = 0 -> Advance(1, Ok, [slots EXCEPT ![2] = "7", ![4] = "L1"], "[]", 0, 0, 0, "cut", Begin \o Success("-"))
         [] pc = 1 -> Advance(2, Ok, [slots EXCEPT ![3] = slots[2]], aggregate, completed, 0, 1, "cut", Begin \o Write(2, slots[2]))
         [] completed = 0 -> Advance(1, [Ok EXCEPT ![3] = "P"], [slots EXCEPT ![2] = "9", ![4] = "L2"], "[7]", 1, 0, 0, "cut", Begin \o Success("-"))
         [] OTHER -> Advance(Join, Ok, [slots EXCEPT ![4] = "L3"], "[7,9]", 2, 0, 0, "cut", Begin \o Success("-"))
FixedStart ==
    /\ pc = 0
    /\ CASE completed < 2 -> Advance(1 + 2*completed, [steps EXCEPT ![1] = "W"],
                  IF completed = 0 THEN [slots EXCEPT ![3] = "L0"] ELSE slots,
                  IF completed = 0 THEN "[]" ELSE aggregate, completed, 0, 0, "cut", Begin)
         [] completed = 2 /\ Race -> Advance(0, [steps EXCEPT ![1] = "F"], slots, aggregate, completed, 0, 0, "failed", Begin)
         [] OTHER -> Advance(Join, Ok, slots, aggregate, completed, 0, 0, "cut", Begin \o Success("-"))
FixedBody ==
    /\ pc \in {1, 3}
    /\ IF Kind = "EvalExpr" THEN
           Advance(0, [steps EXCEPT ![pc+1] = "F"], [slots EXCEPT ![3] = IF completed = 0 THEN "L1" ELSE "L2"],
                   IF completed = 0 THEN "[null]" ELSE "[null,null]", completed+1, 0, 0, "cut", Begin \o ",F" \o ToString(pc))
       ELSE LET value == IF pc = 1 THEN "7" ELSE "9"
            IN Advance(pc+1, Ok, [slots EXCEPT ![completed+1] = value], aggregate, completed, 0, 1, "cut", Begin \o Write(completed, value))
FixedEnd ==
    /\ pc \in {2, 4}
    /\ IF Race THEN Advance(Join, [Ok EXCEPT ![1] = "S"], [slots EXCEPT ![3] = slots[completed+1]],
                 slots[completed+1], completed+1, 0, 0, "cut", Begin \o ",Y0:-" \o Success("-"))
       ELSE Advance(0, Ok, [slots EXCEPT ![3] = IF completed = 0 THEN "L1" ELSE "L2"],
                 IF completed = 0 THEN "[7]" ELSE "[7,9]", completed+1, 0, 0, "cut", Begin \o Success("-"))
GroupJoin ==
    /\ ~Legacy /\ pc = Join
    /\ Advance(pc+1, Ok, slots, aggregate, completed, 0, 0, "cut", Begin \o Write(Width-1, slots[Width]))
Finish ==
    /\ pc = Join+1
    /\ Advance(pc, Ok, slots, aggregate, completed, 0, 1, "finished", Begin \o Success("-"))
Step ==
    /\ outcome = "cut"
    /\ IF scenario = "budget" THEN Advance(pc, steps, slots, aggregate, 0, 0, 0, "refused", "-")
       ELSE LegacyStep \/ EachStep \/ (~Legacy /\ ~Each /\ (FixedStart \/ FixedBody \/ FixedEnd)) \/ GroupJoin \/ Finish
Next == Step \/ (outcome # "cut" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)
TypeOK ==
    /\ scenario \in Cases /\ pc \in 0..(Join+1) /\ turn \in 0..10 /\ completed \in 0..2
    /\ executed \in 0..turn /\ flight \in {0, 2} /\ Len(slots) = Width /\ Len(steps) = Join+2
    /\ steps \in Seq({"P", "S", "W", "F"}) /\ outcome \in {"cut", "failed", "refused", "finished"}
LaneStateSafety == outcome = "failed" => scenario = "all_failed" /\ steps[2] = "F" /\ steps[4] = "F"
GroupResultSafety == outcome = "finished" => flight = 0 /\ aggregate = (IF Race THEN IF scenario = "first" THEN "7" ELSE "9" ELSE "[7,9]")
BudgetMonotonic == outcome = "refused" => pc = 0 /\ slots = Input /\ executed = 0 /\ turn = 1
Progress == <>(outcome # "cut")
====