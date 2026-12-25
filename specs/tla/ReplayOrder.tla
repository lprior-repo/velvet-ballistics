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

MaxLen == 4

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
            /\ hist' = Append(hist, n)
            /\ PrintT("VBROW:" \o Join(hist') \o "|" \o (IF IsWalk(hist') THEN "1" ELSE "0"))
Next == Extend \/ (Len(hist) = MaxLen /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

Agree == Accepts(hist) = IsWalk(hist)
====
