-------------------------- MODULE CheckpointStats --------------------------
EXTENDS Naturals, Sequences, TLC
\* Fields: attempts, selected, shadow match, mismatch, Image.Body, Image.Run.
\* Values 9 and 10 represent u64::MAX-1 and MAX. In a three-operation
\* window no unseeded field exceeds six. No run, sequence or body is retained.
Zero == <<0,0,0,0,0,0>>
Seeds == <<Zero, <<9,9,9,0,9,9>>, <<9,9,0,9,9,9>>>>
\* Record fallback, shadow match, shadow mismatch with two refusals of the
\* same kind, or on-mode selection. Operation 5 drains the whole batch.
Delta == << <<1,0,0,0,1,1>>, <<1,1,1,0,0,1>>, <<1,1,0,1,2,0>>, <<1,1,0,0,0,0>> >>
VARIABLES seed, path, pending, emitted, raw, flushed
vars == <<seed,path,pending,emitted,raw,flushed>>
Clip(n) == IF n > 10 THEN 10 ELSE n
Bound(v) == [i \in 1..6 |-> Clip(v[i])]
Init == /\ seed \in 0..2 /\ path = 0
        /\ pending = Seeds[seed+1] /\ raw = Seeds[seed+1]
        /\ emitted = Zero /\ flushed = Zero
Record(a) ==
    /\ path' = 10*path+a /\ UNCHANGED seed
    /\ pending' = [i \in 1..6 |-> Clip(pending[i]+Delta[a][i])]
    /\ emitted' = Zero /\ flushed' = Zero
    \* Independent unsaturated reference counts, projected only at observation.
    /\ raw' = << raw[1]+1, raw[2]+(IF a = 1 THEN 0 ELSE 1),
                 raw[3]+(IF a = 2 THEN 1 ELSE 0), raw[4]+(IF a = 3 THEN 1 ELSE 0),
                 raw[5]+(CASE a = 1 -> 1 [] a = 3 -> 2 [] OTHER -> 0),
                 raw[6]+(IF a \in {1,2} THEN 1 ELSE 0) >>
TakeLines == /\ path' = 10*path+5 /\ UNCHANGED seed
             /\ emitted' = pending /\ pending' = Zero
             /\ flushed' = raw /\ raw' = Zero
Next == IF path < 100 THEN (\E a \in 1..4 : Record(a)) \/ TakeLines
        ELSE UNCHANGED vars
Aggregated == pending = Bound(raw)
Drained == emitted = Bound(flushed)
Observations == path = 0 \/ PrintT(<<seed,path>> \o pending \o emitted)
=============================================================================
