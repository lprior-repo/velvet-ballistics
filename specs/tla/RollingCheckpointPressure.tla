---- MODULE RollingCheckpointPressure ----
EXTENDS RollingCheckpointWorker
\* Same shard/slot walk as RollingCheckpointWorker. Here every pause is
\* too big for a one-byte cap, and two fresh rows are required to retry.
CONSTANTS FollowGrowth, ForgetCooldown
VARIABLES cursor, large, attempted, rejected
pressure == <<vars, cursor, large, attempted, rejected>>
Begin == /\ turn = 0 /\ home = 1 /\ slot = 1 /\ job = 0 /\ fence = 0
         /\ live = <<257,12,13>> /\ saved = <<0,0,0>> /\ age = <<0,0,0>>
         /\ cursor = 0 /\ large = saved /\ attempted = saved /\ rejected = 0
Limit(n,stop) == IF n + 256 < stop THEN n + 256 ELSE stop
Ready(r) == live[r] > attempted[r] /\ live[r] >= large[r] + 2
Row(kind,n) == PrintT("VBROW:" \o ToString(turn') \o "|" \o kind \o "|" \o ToString(n)
                    \o "|" \o ToString(rejected') \o "|" \o ToString(live'[1]))
Visit == /\ job = 0 /\ home' = At /\ slot' = IF Pick = 0 THEN 1 ELSE Index + 1
         /\ UNCHANGED <<large,rejected>>
         /\ IF Pick = 0 \/ ~Ready(Pick)
            THEN /\ UNCHANGED <<job,cursor,fence,attempted>> /\ Row("Idle",0)
            ELSE /\ job' = Pick /\ fence' = live[Pick] /\ cursor' = Limit(0,fence')
                 /\ attempted' = [attempted EXCEPT ![Pick] = fence'] /\ Row("Read",cursor')
Advance == /\ job # 0 /\ cursor < fence
           /\ cursor' = Limit(cursor, IF FollowGrowth THEN live[job] ELSE fence)
           /\ UNCHANGED <<job,fence,attempted,large,rejected,home,slot>>
           /\ Row("Read",cursor'-cursor)
Oversize == /\ job # 0 /\ cursor = fence /\ rejected' = rejected+1
            /\ large' = IF ForgetCooldown THEN large ELSE [large EXCEPT ![job] = fence]
            /\ UNCHANGED <<home,slot,attempted>> /\ job' = 0 /\ cursor' = 0 /\ fence' = 0
            /\ Row("Oversize",0)
PressureTurn == /\ turn < 15 /\ turn' = turn + 1 /\ UNCHANGED <<saved,age>>
                /\ live' = IF turn' \in {1,9} THEN [live EXCEPT ![1] = @+1] ELSE live
                /\ (Visit \/ Advance \/ Oversize)
SpecPressure == Begin /\ [][PressureTurn]_pressure
WithinFence == cursor <= fence
\* An attempted head alone blocks exact duplicates, but not one-row growth.
\* Probe before adding the second row, then require a fresh attempt on wrap.
Cooldown == /\ (turn = 9 => job = 0 /\ rejected = 3)
            /\ (turn = 13 => job = 1 /\ fence = 259)
            /\ (turn = 15 => rejected = 4 /\ large = <<259,12,13>>)
====
