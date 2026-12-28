---- MODULE ReplayOrder ----
\* Replay acceptance of StepStarted histories over the compiled plan of
\* `repeat` with one body step (the graph of plan_repeat.yaml):
\*   0 -> 1, 1 -> {2, 5}, 2 -> 3, 3 -> 4, 4 -> {2, 5}, 5 -> 6, 6 terminal.
\* Node 4 -> 2 is the one back edge. A history is producible by the plan when
\* it starts at the entry and every consecutive pair is a control edge, or repeats the same step (retry
\* and resumed boundaries re-enter the same step; attempts judge those).
EXTENDS Naturals, Sequences, TLC

Nodes == 0..6
Succ(s) == CASE s = 0 -> {1}
             [] s = 1 -> {2, 5}
             [] s = 2 -> {3}
             [] s = 3 -> {4}
             [] s = 4 -> {2, 5}
             [] s = 5 -> {6}
             [] OTHER -> {}

\* Every history up to four steps, and every history up to eight in which only the
\* last step can be wrong. A repeat body that runs twice needs eight.
MaxLen == 8
FullLen == 4

VARIABLES hist

vars == <<hist>>

\* Replay as implemented: fold over the pairs, judged by plan successors.
Entry == 0
RECURSIVE Edges(_)
Edges(h) == IF Len(h) < 2 THEN TRUE
            ELSE /\ (h[2] = h[1] \/ h[2] \in Succ(h[1]))
                 /\ Edges(Tail(h))
Accepts(h) == Edges(h) /\ (Len(h) > 0 => Head(h) = Entry)

\* The plan's own definition of a producible history, stated per position.
IsWalk(h) == (h # <<>> => h[1] = Entry) /\ \A i \in 1..(Len(h) - 1):
                 \/ h[i + 1] = h[i]
                 \/ h[i + 1] \in Succ(h[i])

\* The rule before this change: steps never move backwards.
Monotone(h) == \A i \in 1..(Len(h) - 1): h[i + 1] >= h[i]

RECURSIVE Join(_)
Join(h) == IF Len(h) = 0 THEN "" ELSE ToString(h[1]) \o Join(SubSeq(h, 2, Len(h)))

Init == hist = <<>> /\ PrintT("VBROW:|1")
Extend == \E n \in Nodes :
            /\ Len(hist) < MaxLen
            /\ Len(hist) < FullLen \/ IsWalk(hist)
            /\ hist' = Append(hist, n)
            /\ PrintT("VBROW:" \o Join(hist') \o "|" \o (IF IsWalk(hist') THEN "1" ELSE "0"))
Next == Extend \/ (~ENABLED Extend /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

Agree == Accepts(hist) = IsWalk(hist)

\* Written from the workflow, not from Succ. The body is 2, 3, 4; it runs once or
\* twice between the start (0, 1) and the finish (5, 6), or not at all.
Schedules == {<<0, 1, 5, 6>>, <<0, 1, 2, 3, 4, 5, 6>>, <<0, 1, 2, 3, 4, 2, 3, 4>>}
Begins(h, schedule) == Len(h) <= Len(schedule) /\ h = SubSeq(schedule, 1, Len(h))
SchedulesReplay == (\E s \in Schedules : Begins(hist, s)) => Accepts(hist)

\* The only way back is from the end of the body to its start, and nothing jumps
\* over the body's steps.
OnlyTheLoopGoesBack ==
    Accepts(hist) => \A i \in 1..(Len(hist) - 1) :
        /\ hist[i + 1] < hist[i] => hist[i] = 4 /\ hist[i + 1] = 2
        /\ hist[i + 1] > hist[i] + 1 => hist[i] = 1 /\ hist[i + 1] = 5
====
