---- MODULE CollectDrive ----
EXTENDS Naturals, Sequences, TLC

VARIABLES scenario, pc, executed, budget, slot0, slot1, slot2,
          taint0, taint1, taint2, collect, cursor, consumed, pages, steps
vars == <<scenario, pc, executed, budget, slot0, slot1, slot2,
          taint0, taint1, taint2, collect, cursor, consumed, pages, steps>>

SourceItems == CASE scenario = "Paged" -> <<7, 9, 11>>
               [] scenario = "Empty" -> <<>>
               [] OTHER -> <<7, 9>>
ItemCount == Len(SourceItems)
ItemLimit == IF scenario = "LimitRefusal" THEN 1 ELSE 10
PageSize == 1
SourceValue == IF ItemCount = 0 THEN "L()" ELSE
               IF ItemCount = 2 THEN "L(7,9)" ELSE "L(7,9,11)"
PageValue(i) == "L(" \o ToString(SourceItems[i]) \o ")"
StartMillis == "1700000000000"
PageState(i) == "C1,1,0," \o ToString(i) \o "," \o ToString(i)
                 \o "," \o ToString(PageSize) \o "," \o ToString(ItemCount)
                 \o "," \o ToString(ItemLimit) \o ",-,"
                 \o StartMillis
RECURSIVE StatusCode(_)
StatusCode(s) == IF Len(s) = 0 THEN "" ELSE Head(s) \o StatusCode(Tail(s))
InitSteps == <<"P", "P", "P", "P", "P", "P", "P">>

Record(kind, event) ==
    PrintT("VBROW:" \o kind \o "|" \o scenario \o "|" \o ToString(pc)
        \o (IF kind = "Finish" THEN "|Finished|" ELSE "|StepBudgetExhausted|") \o ToString(pc') \o "|" \o ToString(executed')
        \o "|" \o ToString(budget) \o ">" \o ToString(budget')
        \o "|" \o slot0' \o "|" \o slot1' \o "|" \o slot2'
        \o "|" \o taint0' \o "|" \o taint1' \o "|" \o taint2'
        \o "|" \o collect' \o "|" \o StatusCode(steps') \o "|" \o event
        \o "|" \o ToString(consumed') \o "|" \o ToString(pages'))

Init ==
    /\ scenario \in {"Paged", "Empty", "LimitRefusal"}
    /\ pc = 0 /\ executed = 0 /\ budget = 1
    /\ slot0 = SourceValue /\ slot1 = "-" /\ slot2 = "-"
    /\ taint0 = "Secret" /\ taint1 = "-" /\ taint2 = "-"
    /\ collect = "-" /\ cursor = 0 /\ consumed = 0 /\ pages = 0
    /\ steps = InitSteps

StartPaged ==
    /\ scenario = "Paged" /\ pc = 0 /\ budget = 1
    /\ ItemCount > 0 /\ ItemCount <= ItemLimit
    /\ pc' = 1 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot1' = PageValue(1) /\ taint1' = taint0
    /\ collect' = PageState(1) /\ cursor' = PageSize
    /\ consumed' = PageSize /\ pages' = 1
    /\ steps' = [steps EXCEPT ![1] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot2, taint0, taint2>>
    /\ Record("CollectStart", "A0,W1:L(7):Secret:P1,1,0,1,1,1,3,10,-,1700000000000,Z0:1")

StartEmpty ==
    /\ scenario = "Empty" /\ pc = 0 /\ budget = 1 /\ ItemCount = 0
    /\ pc' = 4 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot1' = "L()" /\ taint1' = taint0 /\ collect' = "-"
    /\ cursor' = 0 /\ consumed' = 0 /\ pages' = 0
    /\ steps' = [steps EXCEPT ![1] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot2, taint0, taint2>>
    /\ Record("CollectStart", "A0,W1:L():Secret:-,Z0:1")

StartRefused ==
    /\ scenario = "LimitRefusal" /\ pc = 0 /\ budget = 1
    /\ ItemCount > ItemLimit
    /\ pc' = 5 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot2' = "I64(0)" /\ taint2' = "Clean" /\ collect' = "-"
    /\ steps' = [steps EXCEPT ![1] = "F"]
    /\ UNCHANGED <<scenario, slot0, slot1, taint0, taint1, collect,
                    cursor, consumed, pages>>
    /\ Record("CollectStart", "A0,W2:I64(0):Clean:-,F0")

CollectPageStep ==
    /\ scenario = "Paged" /\ pc = 1 /\ budget = 1
    /\ pc' = 2 /\ executed' = executed + 1 /\ budget' = 0
    /\ steps' = [steps EXCEPT ![2] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot1, slot2, taint0, taint1, taint2,
                    collect, cursor, consumed, pages>>
    /\ Record("CollectPage", "A1,Z1:-")

BodyStep ==
    /\ scenario = "Paged" /\ pc = 2 /\ budget = 1
    /\ pc' = 3 /\ executed' = executed + 1 /\ budget' = 0
    /\ steps' = [steps EXCEPT ![3] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot1, slot2, taint0, taint1, taint2,
                    collect, cursor, consumed, pages>>
    /\ Record("Nop", "A2,Z2:-")

NextPage ==
    /\ scenario = "Paged" /\ pc = 3 /\ budget = 1 /\ cursor < ItemCount
    /\ pc' = 1 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot1' = PageValue(cursor + PageSize) /\ taint1' = taint1
    /\ cursor' = cursor + PageSize /\ collect' = PageState(cursor + PageSize)
    /\ consumed' = consumed + PageSize /\ pages' = pages + 1
    /\ steps' = [steps EXCEPT ![2] = "P", ![3] = "P", ![4] = "P"]
    /\ UNCHANGED <<scenario, slot0, slot2, taint0, taint2>>
    /\ Record("CollectNext", "A3,W1:" \o PageValue(cursor + PageSize)
          \o ":Secret:P1,1,0," \o ToString(cursor + PageSize)
          \o "," \o ToString(cursor + PageSize) \o ",1," \o ToString(ItemCount)
          \o ",10,-,1700000000000,Z3:-")

NextExhausted ==
    /\ scenario = "Paged" /\ pc = 3 /\ budget = 1 /\ cursor = ItemCount
    /\ pc' = 4 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot1' = SourceValue /\ taint1' = taint1 /\ collect' = "-"
    /\ cursor' = cursor /\ consumed' = consumed /\ pages' = pages
    /\ steps' = [steps EXCEPT ![4] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot2, taint0, taint2>>
    /\ Record("CollectNext", "A3,W1:" \o SourceValue \o ":Secret:-,Z3:-")

FinishPaged ==
    /\ scenario = "Paged" /\ pc = 4 /\ budget = 1
    /\ pc' = 6 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot2' = slot1 /\ taint2' = taint1
    /\ steps' = [steps EXCEPT ![5] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot1, taint0, taint1, collect,
                    cursor, consumed, pages>>
    /\ Record("CollectFinish", "A4,W2:" \o SourceValue
          \o ":Secret:F1,1,Z4:2")

FinishEmpty ==
    /\ scenario = "Empty" /\ pc = 4 /\ budget = 1
    /\ pc' = 6 /\ executed' = executed + 1 /\ budget' = 0
    /\ slot2' = slot1 /\ taint2' = taint1
    /\ steps' = [steps EXCEPT ![5] = "S"]
    /\ UNCHANGED <<scenario, slot0, slot1, taint0, taint1, collect,
                    cursor, consumed, pages>>
    /\ Record("CollectFinish", "A4,W2:L():Secret:F1,1,Z4:2")

HandlerFinish ==
    /\ scenario = "LimitRefusal" /\ pc = 5 /\ budget = 1
    /\ executed' = executed + 1 /\ budget' = 0
    /\ steps' = [steps EXCEPT ![6] = "S"]
    /\ UNCHANGED <<scenario, pc, slot0, slot1, slot2, taint0, taint1, taint2,
                    collect, cursor, consumed, pages>>
    /\ Record("Finish", "A5,Z5:-")

FinishResult ==
    /\ scenario \in {"Paged", "Empty"} /\ pc = 6 /\ budget = 1
    /\ executed' = executed + 1 /\ budget' = 0
    /\ steps' = [steps EXCEPT ![7] = "S"]
    /\ UNCHANGED <<scenario, pc, slot0, slot1, slot2, taint0, taint1, taint2,
                    collect, cursor, consumed, pages>>
    /\ Record("Finish", "A6,Z6:-")

Done == (scenario = "LimitRefusal" /\ pc = 5 /\ steps[6] = "S")
        \/ (scenario \in {"Paged", "Empty"} /\ pc = 6 /\ steps[7] = "S")
RefillBudget ==
    /\ budget = 0 /\ ~Done /\ budget' = 1
    /\ UNCHANGED <<scenario, pc, executed, slot0, slot1, slot2,
                    taint0, taint1, taint2, collect, cursor, consumed, pages, steps>>
Progress == StartPaged \/ StartEmpty \/ StartRefused \/ CollectPageStep
            \/ BodyStep \/ NextPage \/ NextExhausted \/ FinishPaged
            \/ FinishEmpty \/ HandlerFinish \/ FinishResult
Next == Progress \/ RefillBudget \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Progress) /\ WF_vars(RefillBudget)

TypeOK ==
    /\ scenario \in {"Paged", "Empty", "LimitRefusal"}
    /\ pc \in 0..6 /\ executed \in 0..12 /\ budget \in 0..1
    /\ slot0 \in {"L(7,9,11)", "L()", "L(7,9)"}
    /\ slot1 \in {"-", "L(7)", "L(9)", "L(11)", "L()", "L(7,9,11)"}
    /\ slot2 \in {"-", "I64(0)", "L(7,9,11)", "L()"}
    /\ taint0 = "Secret" /\ taint1 \in {"-", "Secret"}
    /\ taint2 \in {"-", "Clean", "Secret"}
    /\ collect \in {"-", "C1,1,0,1,1,1,3,10,-,1700000000000",
                     "C1,1,0,2,2,1,3,10,-,1700000000000",
                     "C1,1,0,3,3,1,3,10,-,1700000000000"}
    /\ cursor \in 0..3 /\ consumed \in 0..3 /\ pages \in 0..3
    /\ steps \in Seq({"P", "S", "F"}) /\ Len(steps) = 7
SourcePreserved == slot0 = SourceValue
CollectCoherence == (collect # "-") => pc \in {1, 2, 3}
CursorAccounting == consumed = cursor /\ pages = cursor
CollectStateValid == (collect = "-") \/ (collect = PageState(cursor))
TerminalHasNoCollectState == Done => collect = "-"
FiniteProgress == <>Done
====
