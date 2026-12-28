---- MODULE LoopDrive ----
EXTENDS Naturals, Sequences, TLC
CONSTANT Cases
VARIABLES c, pc, cursor, attempt, executed, states, slots, done
vars == <<c,pc,cursor,attempt,executed,states,slots,done>>
Each == c \in {"foreach_empty","foreach_two","foreach_limit"}
Reduce == c \in {"reduce_empty","reduce_two","reduce_limit"}
Repeat == c \in {"repeat_one","repeat_two","repeat_attempt"}
Empty == c \in {"foreach_empty","reduce_empty"}
Limit == c \in {"foreach_limit","reduce_limit"}
Maximum == IF c = "repeat_one" THEN 1 ELSE 2
Packed(n) == IF Maximum = 1 THEN (IF n = 0 THEN "4294967296" ELSE "4294967297")
             ELSE CASE n = 0 -> "8589934592" [] n = 1 -> "8589934593" [] OTHER -> "8589934594"
Put(s,i,v) == [s EXCEPT ![i+1] = v]
Put2(s,i,v,j,w) == Put(Put(s,i,v),j,w)
RECURSIVE Join(_,_)
Join(s,sep) == IF Len(s) = 1 THEN Head(s) ELSE Head(s) \o sep \o Join(Tail(s),sep)
Init == /\ c \in Cases /\ pc = 0 /\ cursor = 0 /\ attempt = 0 /\ executed = 0 /\ done = FALSE
        /\ states = <<"P","P","P","P","P","P">>
        /\ slots = <<IF Repeat THEN "-" ELSE IF Empty THEN "[]S" ELSE "[7,9]S", "-","-","-","-",IF Each THEN "[]S" ELSE "-","-">>
Start == IF Each THEN "ForEachStart" ELSE "ReduceStart"
EndPC == IF Repeat THEN 5 ELSE 4
Kind == IF pc = EndPC THEN "Finish" ELSE IF Repeat THEN
          CASE pc = 0 -> "RepeatStart" [] pc = 1 /\ c = "repeat_attempt" -> "RepeatAttempt"
            [] pc = 1 \/ (pc = 2 /\ c = "repeat_attempt") -> "SetConst" [] pc = 2 -> "Copy"
            [] pc = 3 -> "RepeatCheck" [] OTHER -> "RepeatFinish"
        ELSE CASE pc = 0 -> Start [] pc = 1 -> IF Each THEN "BuildList" ELSE "Copy"
               [] pc = 2 -> IF Each THEN "ForEachNext" ELSE "ReduceNext"
               [] OTHER -> IF Each THEN "ForEachJoin" ELSE "ReduceFinish"
Refuse == pc = 0 /\ Limit
Back == IF Repeat THEN pc = 3 /\ attempt+1 < Maximum ELSE pc = 2 /\ cursor < 2
Target == CASE Refuse \/ pc = EndPC -> pc [] pc = 0 /\ Empty -> 3 [] Back -> 1 [] OTHER -> pc + 1
Output == CASE pc = EndPC \/ Kind = "RepeatAttempt" -> "-"
            [] Repeat -> CASE pc \in {0,3} -> "0" [] pc = 4 -> "5" [] Kind = "SetConst" -> "3" [] OTHER -> "4"
            [] pc = 0 -> "2" [] pc = 1 -> IF Each THEN "5" ELSE "1"
            [] pc = 2 -> IF Each THEN "1" ELSE "0" [] OTHER -> IF Each THEN "6" ELSE "4"
NextSlots == CASE Refuse \/ pc = EndPC \/ Kind = "RepeatAttempt" -> slots
               [] Repeat -> CASE pc = 0 -> Put(slots,0,Packed(0) \o "C")
                               [] pc = 3 -> Put(slots,0,Packed(attempt+1) \o "C")
                               [] pc = 4 -> Put(slots,5,IF c = "repeat_attempt" THEN slots[4] ELSE slots[5])
                               [] Kind = "SetConst" -> Put(slots,3,"42C") [] OTHER -> Put(slots,4,slots[4])
               [] pc = 0 /\ Each -> IF Empty THEN Put(slots,2,"[]S") ELSE Put2(slots,1,"7S",2,"[0,1]S")
               [] pc = 0 -> IF Empty THEN Put(slots,1,"42C") ELSE Put(Put2(slots,1,"42C",0,"7S"),2,"[0,1]S")
               [] pc = 1 -> IF Each THEN Put(slots,5,IF cursor=1 THEN "[7]S" ELSE "[9]S") ELSE Put(slots,1,slots[1])
               [] pc = 2 -> IF Back THEN Put2(slots,IF Each THEN 1 ELSE 0,"9S",2,"[0,2]S") ELSE slots
               [] OTHER -> IF Each THEN Put(slots,6,slots[6]) ELSE Put(slots,4,slots[2])
Writes == CASE Refuse \/ Output = "-" -> <<>>
             [] Reduce /\ pc = 0 -> IF Empty THEN <<1>> ELSE <<1,0,2>>
             [] ~Repeat /\ pc = 2 -> IF Back THEN <<IF Each THEN 1 ELSE 0,2>> ELSE <<>>
             [] OTHER -> <<CHOOSE i \in 0..6 : ToString(i) = Output>>
Write(i) == ",W" \o ToString(i) \o "=" \o NextSlots[i+1]
Evidence == "B" \o ToString(pc) \o (IF Refuse THEN "" ELSE
           (IF Len(Writes) = 0 THEN "" ELSE Join([i \in 1..Len(Writes) |-> Write(Writes[i])],""))
           \o ",Y" \o ToString(pc) \o ":" \o Output)
Result == CASE Refuse -> IF Each THEN "for_each_limit" ELSE "reduce_limit"
            [] pc = EndPC -> "Finished" [] OTHER -> "Cut"
Step == /\ ~done /\ UNCHANGED c /\ pc' = Target /\ slots' = NextSlots
        /\ done' = (Refuse \/ pc = EndPC) /\ executed' = IF Refuse THEN executed ELSE executed + 1
        /\ cursor' = IF ~Repeat /\ ~Refuse /\ ~Empty /\ (pc = 0 \/ Back) THEN cursor+1 ELSE cursor
        /\ attempt' = IF Repeat /\ pc = 3 THEN attempt + 1 ELSE attempt
        /\ states' = IF Back THEN [i \in 1..6 |-> IF i \in 2..(pc+1) THEN "P" ELSE states[i]]
                     ELSE Put(states,pc,IF Refuse THEN "F" ELSE "S")
        /\ PrintT("VBROW:" \o Kind \o "|" \o c \o "|" \o ToString(executed) \o "|" \o ToString(pc)
            \o "|" \o ToString(pc') \o "|" \o ToString(executed') \o "|" \o Join(states',"") \o "|" \o Result
            \o "|" \o Evidence \o "|" \o Join(slots',";"))
Next == Step \/ (done /\ UNCHANGED vars)
FairSpec == Init /\ [][Next]_vars /\ WF_vars(Step)
TypeOK == /\ Each \/ Reduce \/ Repeat
          /\ done \in BOOLEAN /\ states \in [1..6 -> {"P","S","F"}] /\ Len(slots) = 7
PCValid == pc \in 0..EndPC
ProgressBound == executed \in 0..9
CursorAndAttemptBound == /\ cursor \in 0..2 /\ attempt \in 0..Maximum
                         /\ (Repeat => cursor = 0) /\ (~Repeat => attempt = 0)
ControlCoherence == /\ (Limit /\ done => executed = 0 /\ pc = 0 /\ states[1] = "F")
                    /\ (~Limit /\ done => pc = EndPC /\ states[pc+1] = "S")
                    /\ (Repeat /\ pc >= 4 => attempt = Maximum)
BodyPendingAtEntry == ~done => states[pc+1] = "P"
\* The input list holds two items, or none. A loop that finished has visited each
\* item once: one start, a body and a next step per item, then the join and Finish.
Items == IF Empty THEN 0 ELSE 2
EveryItemVisited == done /\ ~Limit /\ ~Repeat =>
    /\ cursor = Items
    /\ executed = 3 + 2 * Items
    /\ Each /\ Items > 0 => slots[7] = "[9]S"
FiniteProgress == <>done
====
