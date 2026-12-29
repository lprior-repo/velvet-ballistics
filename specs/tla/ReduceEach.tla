----------------------------- MODULE ReduceEach -----------------------------
EXTENDS Integers, Sequences, TLC
CONSTANT Bug
VARIABLES n, container, pc, i, acc, item, captured, image
vars == <<n, container, pc, i, acc, item, captured, image>>

\* A cell is <<value, taint>>. 0 = Clean, 2 = Secret. The cursor i counts
\* committed items. The body captures price + 0, then adds it to total.
Prices == <<4, 9, -3>>
Marks == <<0, 2, 0>>
Join(a,b) == IF a = 2 \/ b = 2 THEN 2 ELSE 0
Empty == <<0,0>>
Init == /\ n \in {0,1,3} /\ container \in {0,2}
        /\ pc = "start" /\ i = 0 /\ image = <<>>
        /\ acc = Empty /\ item = Empty /\ captured = Empty

Start == /\ pc = "start" /\ acc' = <<10,0>> /\ pc' = "advance"
         /\ UNCHANGED <<i, item, captured, image>>
Advance == /\ pc = "advance" /\ i < n
           /\ item' = <<Prices[i+1], IF Bug = 1 THEN container
                                      ELSE Join(container, Marks[i+1])>>
           /\ pc' = "body" /\ UNCHANGED <<i, acc, captured, image>>
Capture == /\ pc = "body" /\ captured' = item /\ pc' = "cut"
           /\ UNCHANGED <<i, acc, item, image>>
Crash == /\ pc = "cut" /\ image' = <<i,acc,item,captured>>
         /\ pc' = "down" /\ i' = 0 /\ acc' = Empty
         /\ item' = Empty /\ captured' = Empty
Restart == /\ pc = "down" /\ i' = image[1] /\ acc' = image[2]
           /\ item' = image[3] /\ captured' = IF Bug = 2 THEN Empty ELSE image[4]
           /\ image' = <<>> /\ pc' = "add"
Commit == /\ pc = "add" /\ i' = i+1 /\ pc' = "advance"
          /\ acc' = IF Bug = 3 THEN acc ELSE
                    <<acc[1]+captured[1], Join(acc[2],captured[2])>>
          /\ UNCHANGED <<item,captured,image>>
Finish == /\ pc = "advance" /\ i = n /\ pc' = "done"
          /\ UNCHANGED <<i,acc,item,captured,image>>
Next == /\ UNCHANGED <<n,container>>
        /\ (Start \/ Advance \/ Capture \/ Crash \/ Restart \/ Commit \/ Finish
            \/ (pc = "done" /\ UNCHANGED vars))

\* Independent prefix oracle, including the clean item after the secret.
Prefix == pc \notin {"start","down"} =>
          /\ i \in 0..n
          /\ acc = <<(<<10,14,23,20>>)[i+1],
                     IF i >= 2 \/ (i > 0 /\ container = 2) THEN 2 ELSE 0>>
Binding == pc \in {"body","cut","add"} =>
           /\ i < n
           /\ item = <<Prices[i+1], IF i = 1 THEN 2 ELSE container>>
Resume == pc = "add" => captured = item

\* Sorted trace key: length, container mark, ordinal, phase. Append live cells.
Row(j,p) == <<n,container,j,p>> \o acc
Emit == CASE pc = "body" -> PrintT(Row(i+1,1) \o item)
          [] pc = "add" -> PrintT(Row(i+1,2) \o item \o captured)
          [] pc = "advance" /\ i > 0 -> PrintT(Row(i,3))
          [] pc = "done" -> PrintT(Row(i,4))
          [] OTHER -> TRUE
=============================================================================
