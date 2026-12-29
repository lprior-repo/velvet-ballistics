---- MODULE RollingCheckpointWorker ----
EXTENDS Naturals, Sequences, TLC
\* One-slice jobs, stable active membership, every=1. Each run starts at
\* its own gate prefix (generation 1). A new durable evidence row arrives
\* between every read and store, keeping even the just-served run due.
CONSTANT ResetCursor, ChaseHead
VARIABLES turn, home, slot, job, fence, live, saved, age
vars == <<turn, home, slot, job, fence, live, saved, age>>
Shards == << <<1,2>>, <<>>, <<3>> >>
Runs == 1..3
Init == /\ turn = 0 /\ home = 1 /\ slot = 1 /\ job = 0 /\ fence = 0
        /\ live = <<1,1,1>> /\ saved = <<0,0,0>> /\ age = <<0,0,0>>
\* At most one shard boundary per pick. An empty home costs a turn.
Same == slot <= Len(Shards[home])
At == IF Same THEN home ELSE (home % Len(Shards)) + 1
Index == IF Same THEN slot ELSE 1
Pick == IF Shards[At] = <<>> THEN 0 ELSE Shards[At][Index]
Emit(kind,r) == PrintT("VBROW:" \o ToString(turn') \o "|" \o kind \o "|" \o ToString(r)
    \o "|" \o ToString(saved'[1]) \o "|" \o ToString(saved'[2]) \o "|" \o ToString(saved'[3]))
Scan == /\ job = 0 /\ home' = At /\ job' = Pick /\ UNCHANGED saved
        /\ IF Pick = 0 THEN /\ slot' = 1 /\ UNCHANGED <<live,fence>> /\ Emit("Idle",0)
           ELSE /\ live[Pick] > saved[Pick] /\ slot' = Index+1
                /\ fence' = live[Pick] /\ live' = [live EXCEPT ![Pick] = @+1]
                /\ Emit("Read",Pick)
Publish == /\ job # 0 /\ job' = 0 /\ fence' = 0 /\ UNCHANGED live
           /\ home' = IF ResetCursor THEN 1 ELSE home
           /\ slot' = IF ResetCursor THEN 1 ELSE slot
           /\ saved' = [saved EXCEPT ![job] = IF ChaseHead THEN live[job] ELSE fence]
           /\ Emit("Store",job)
Next == /\ turn < 21 /\ turn' = turn + 1
        /\ age' = [r \in Runs |-> IF r = job THEN 0 ELSE age[r]+1]
        /\ (Scan \/ Publish)
Spec == Init /\ [][Next]_vars
\* Three read/write pairs and one empty shard: each rolling seven-turn
\* window must publish all three runs, not merely make global progress.
NoStarvation == \A r \in Runs : age[r] < 7
FrozenPrefix == \A r \in Runs : live[r] = saved[r] + (IF job = r THEN 2 ELSE 1)
====
