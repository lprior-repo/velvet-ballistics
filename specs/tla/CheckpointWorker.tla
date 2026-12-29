---- MODULE CheckpointWorker ----
\* One active run, with a scheduling hint retained throughout. Crash and
\* replacement of durable images are covered separately by RunCheckpoint.
\* Positions are counts of rows. Grow appends a batch; the target is frozen.
EXTENDS Naturals, TLC, Sequences
VARIABLES live, attempted, saved, large, target, cursor, pause, correct
vars == <<live, attempted, saved, large, target, cursor, pause, correct>>
Positions == {255,256,257,258,511,512,513,514,515,769}
Pauses == {257,511,512,514,769}
Every == 256
Base == IF saved > large THEN saved ELSE large
Ready == live > attempted /\ live >= Base + Every
Limit(at, fence) == IF at + 256 < fence THEN at + 256 ELSE fence
Latest(at) == LET cuts == {p \in Pauses : p <= at /\ p >= Base + Every}
              IN IF cuts = {} THEN 0 ELSE CHOOSE p \in cuts : \A q \in cuts : q <= p

Init == /\ live = 255 /\ attempted = 0 /\ saved = 0 /\ large = 0
        /\ target = 0 /\ cursor = 0 /\ pause = 0 /\ correct = TRUE
TypeOK == /\ live \in Positions /\ attempted <= live /\ saved <= attempted /\ large <= attempted
          /\ saved \in Pauses \cup {0} /\ cursor <= target /\ pause <= cursor
          /\ (target = 0 \/ target = attempted)
ExactEligibility == Ready = (attempted < live /\ saved + 256 <= live /\ large + 256 <= live)
ExactStep == correct

\* Every emitted transition is replayed against Progress and checkpoint_due.
State == ToString(live) \o "|" \o ToString(attempted) \o "|" \o ToString(saved)
         \o "|" \o ToString(large) \o "|" \o ToString(target) \o "|" \o ToString(cursor)
         \o "|" \o ToString(pause) \o "|" \o ToString(Ready)
Emit(kind) == PrintT("VBROW:" \o kind \o "|" \o State \o "|" \o State')
Grow == /\ live' \in Positions /\ live' > live
        /\ UNCHANGED <<attempted, saved, large, target, cursor, pause, correct>>
        /\ Emit("Grow")

\* Begin reads the first slice in the same turn as the sync fence. A failed
\* fence records the attempt without admitting a single row to replay.
Read == /\ IF target = 0 THEN Ready ELSE cursor < target
        /\ target' = IF target = 0 THEN live ELSE target
        /\ attempted' = target'
        /\ cursor' = Limit(cursor, target')
        /\ pause' = Latest(cursor')
        /\ UNCHANGED <<live, saved, large>>
        /\ correct' = (target' = (IF target = 0 THEN live ELSE target)
                        /\ attempted' = target' /\ cursor < cursor' /\ cursor' <= cursor + 256
                        /\ (cursor' = target' \/ cursor' = cursor + 256)
                        /\ (pause' = 0 \/ pause' \in Pauses)
                        /\ (pause' = 0 \/ (pause' >= saved + 256 /\ pause' >= large + 256))
                        /\ \A p \in Pauses : (p <= cursor' /\ p >= Base + 256) => p <= pause')
        /\ Emit("Read")

Finish(kind) ==
    /\ CASE kind = "FenceFailure" -> target = 0 /\ Ready
         [] kind = "Failure" -> target > 0
         [] kind = "Discard" -> target > 0 /\ cursor = target /\ pause = 0
         [] OTHER -> target > 0 /\ cursor = target /\ pause > 0
    /\ live' = live /\ target' = 0 /\ cursor' = 0 /\ pause' = 0
    /\ attempted' = IF target = 0 THEN live ELSE attempted
    /\ saved' = IF kind = "Store" THEN pause ELSE saved
    /\ large' = IF kind = "Oversize" THEN target ELSE large
    /\ correct' = (/\ attempted' = (IF kind = "FenceFailure" THEN live ELSE target)
                    /\ (IF kind = "Store" THEN saved' = pause ELSE saved' = saved)
                    /\ (IF kind = "Oversize" THEN large' = attempted ELSE large' = large))
    /\ Emit(kind)
Next == Grow \/ Read \/ (\E k \in {"FenceFailure","Failure","Discard","Store","Oversize"} : Finish(k))
        \/ (live = 769 /\ target = 0 /\ ~Ready /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
====
