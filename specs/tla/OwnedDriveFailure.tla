----------------------- MODULE OwnedDriveFailure -----------------------
EXTENDS Naturals, Sequences, TLC
VARIABLES path, turn, held, checked, tracked, terminal, seq, cost
vars == <<path,turn,held,checked,tracked,terminal,seq,cost>>
Owned == held \/ checked \/ tracked
\* A second run in the same tenant keeps three units throughout. The
\* failed activation owns five units and starts writing at sequence 50.
Init == /\ path \in {"live","checked","runtime","terminal","free"}
        /\ turn = 4 /\ held = FALSE /\ tracked = TRUE
        /\ checked = TRUE /\ terminal = FALSE
        /\ seq = 50 /\ cost = 8
\* First append refused before commit: the original frame is restored.
Refuse == /\ turn = 4 /\ turn' = 0 /\ held' = TRUE /\ checked' = FALSE
          /\ UNCHANGED <<tracked,terminal,seq,cost>>
\* At the next cleanup boundary the caller can still hold the frame,
\* keep only a checkout or runtime marker, or have released ownership.
Transfer == /\ turn = 0 /\ turn' = 1
            /\ held' = (path = "live") /\ checked' = (path = "checked")
            /\ tracked' = (path \in {"live","runtime"})
            /\ terminal' = (path = "terminal") /\ UNCHANGED <<seq,cost>>
Cleanup == /\ turn \in {1,2} /\ turn' = turn + 1
           /\ UNCHANGED <<held,checked,tracked,terminal>>
           /\ seq' = IF Owned THEN seq ELSE 0
           /\ cost' = IF Owned THEN cost ELSE 3
Next == /\ UNCHANGED path
        /\ (Refuse \/ Transfer \/ Cleanup \/ (turn = 3 /\ UNCHANGED vars))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Bit(b) == IF b THEN "1|" ELSE "0|"
Rollback == turn # 4 =>
            /\ (turn <= 1 => seq = 50 /\ cost = 8)
            /\ (turn = 0 => held /\ tracked /\ ~checked)
            /\ PrintT("VBROW:" \o path \o "|" \o ToString(turn) \o "|"
               \o Bit(held) \o Bit(checked) \o Bit(tracked) \o Bit(terminal)
               \o Bit(Owned) \o ToString(seq) \o "|" \o ToString(cost))
Retain == path \in {"live","runtime","checked"} => cost = 8 /\ seq = 50
Release == turn \in {2,3} /\ path \in {"terminal","free"} => cost = 3 /\ seq = 0
Progress == <>(turn = 3)
=========================================================================
