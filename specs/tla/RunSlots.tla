---- MODULE RunSlots ----
EXTENDS Integers, Sequences, TLC
\* Volatile RunAggregate projection shared by ShardOwnership and RunLifetime.
\* Each table has capacity one (0 = empty). Two competing keys are off the
\* active map, so only checkout authorizes publication. Key 3 is terminal.
VARIABLES held, key, value, audit
vars == <<held,key,value,audit>>
Init == /\ held = 0 /\ key = 0 /\ value = 0 /\ audit = <<0,0,0,0,0,0,0>>
Code(h,k,v) == ToString(h) \o ToString(k) \o ToString(v)
Log(op,r,v,result) ==
    /\ audit' = <<held,key,value,op,r,v,result>>
    /\ PrintT("VBROW:" \o Code(held,key,value) \o Code(op,r,v) \o ToString(result) \o Code(held',key',value'))
CheckOut(r) ==
    /\ held' = IF held = 0 THEN r ELSE held
    /\ UNCHANGED <<key,value>>
    /\ Log(1,r,0,IF held = r THEN 4 ELSE IF held # 0 THEN 5 ELSE 0)
CheckIn(r) ==
    /\ held' = IF held = r THEN 0 ELSE held
    /\ UNCHANGED <<key,value>> /\ Log(2,r,0,0)
Insert(r,v) ==
    LET result == CASE v = 3 -> 6 [] v # 3 ->
                     IF r = 3 THEN 4 ELSE IF held # r THEN 7
                     ELSE IF key \notin {0,r} THEN 5 ELSE value
    IN /\ key' = IF result < 4 THEN r ELSE key
       /\ value' = IF result < 4 THEN v ELSE value
       /\ UNCHANGED held /\ Log(3,r,v,result)
Remove(r) ==
    /\ key' = IF key = r THEN 0 ELSE key
    /\ value' = IF key = r THEN 0 ELSE value
    /\ UNCHANGED held /\ Log(4,r,0,0)
Next == \/ \E r \in 1..2 : CheckOut(r) \/ CheckIn(r) \/ Remove(r)
        \/ \E r,v \in 1..3 : Insert(r,v)
Spec == Init /\ [][Next]_vars
H == audit[1]
K == audit[2]
V == audit[3]
Op == audit[4]
R == audit[5]
Arg == audit[6]
Result == audit[7]
CheckoutExclusive == Op = 1 =>
    /\ <<key,value>> = <<K,V>>
    /\ IF H = 0 THEN held = R /\ Result = 0
       ELSE held = H /\ Result = (IF R = H THEN 4 ELSE 5)
CheckinLocal == Op = 2 => <<held,key,value>> = <<IF H = R THEN 0 ELSE H,K,V>>
Publication == Op = 3 =>
    /\ held = H
    /\ IF Arg # 3 /\ R # 3 /\ H = R /\ K \in {0,R}
       THEN <<key,value,Result>> = <<R,Arg,V>>
       ELSE /\ <<key,value>> = <<K,V>>
            /\ Result = (IF Arg = 3 THEN 6 ELSE IF R = 3 THEN 4 ELSE IF R # H THEN 7 ELSE 5)
RemovalLocal == Op = 4 => held = H /\ <<key,value>> = (IF R = K THEN <<0,0>> ELSE <<K,V>>)
====
