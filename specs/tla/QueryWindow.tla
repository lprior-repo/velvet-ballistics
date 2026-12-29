----------------------------- MODULE QueryWindow -----------------------------
EXTENDS Naturals, Sequences, TLC
\* All interleavings of three bounded workloads. Two distinct keys fit.
\* Updates retain FIFO age. Keys 1..3 represent (1,1), (1,2), (2,1).
\* Values 0..3: unknown, queued, applied, dropped for ownership.
Writes == << <<1,1>>, <<2,1>>, <<1,2>>, <<3,1>>, <<2,3>>, <<3,2>> >>
\* Run, reason. Zero releases the run. A refresh moves it to the back.
\* Run 2 is a capacity deferral. The two-slot refusal FIFO cannot evict it.
Holds == << <<3,1>>, <<2,1>>, <<5,1>>, <<3,2>>, <<4,1>>, <<2,0>>, <<3,0>>, <<4,0>> >>
VARIABLES t, table, e, pending, lost, history, s, held, waiting
Ticket == <<t,table>>
Events == <<e,pending,lost,history>>
Aside == <<s,held,waiting>>
Init == /\ t = 0 /\ table = <<>>
        /\ e = 0 /\ pending = 0 /\ lost = 0 /\ history = <<>>
        /\ s = 0 /\ held = <<>> /\ waiting = <<>>
Put(q,x) == Append(IF Len(q) = 2 THEN Tail(q) ELSE q,x)
Upsert(q,x) ==
    IF \E i \in DOMAIN q : q[i][1] = x[1]
    THEN [i \in DOMAIN q |-> IF q[i][1] = x[1] THEN x ELSE q[i]]
    ELSE Put(q,x)
Record == /\ t < Len(Writes)
          /\ t' = t+1 /\ table' = Upsert(table,Writes[t+1])
          /\ UNCHANGED <<Events,Aside>>
Emit == /\ e < 5 /\ e # 3
        /\ e' = e+1
        /\ pending' = IF pending = 2 THEN pending ELSE pending+1
        /\ lost' = IF pending = 2 THEN lost+1 ELSE lost
        /\ history' = Put(history,IF e < 3 THEN e ELSE e-1)
        /\ UNCHANGED <<Ticket,Aside>>
Drain == /\ e = 3 /\ e' = 4 /\ pending' = 0
         /\ UNCHANGED <<history,lost,Ticket,Aside>>
Update == /\ s < Len(Holds) /\ s' = s+1
          /\ LET x == Holds[s+1]
                 rest == SelectSeq(held,LAMBDA y: y[1] # x[1])
             IN /\ held' = IF x[2] = 0 \/ x[1] = 2 THEN rest ELSE Put(rest,x)
                /\ waiting' = IF x[1] # 2 THEN waiting
                              ELSE IF x[2] = 0 THEN <<>> ELSE <<x>>
          /\ UNCHANGED <<Ticket,Events>>
Next == Record \/ Emit \/ Drain \/ Update \/
        (t = 6 /\ e = 5 /\ s = 8 /\ UNCHANGED <<Ticket,Events,Aside>>)
Lookup(k) == LET hits == SelectSeq(table,LAMBDA x: x[1] = k)
             IN IF hits = <<>> THEN 0 ELSE hits[Len(hits)][2]
TicketSafety == /\ Len(table) <= 2
                /\ (t = 3 => Lookup(1) = 2 /\ Lookup(2) = 1)
                /\ (t = 4 => Lookup(1) = 0 /\ Lookup(2) = 1)
                /\ (t = 5 => Lookup(1) = 0 /\ Lookup(2) = 3 /\ Lookup(3) = 1)
LossSafety == /\ lost + pending + (IF e >= 4 THEN 2 ELSE 0) =
                  (IF e >= 4 THEN e-1 ELSE e)
              /\ pending <= 2 /\ Len(history) <= 2
              /\ (e \in 3..4 => history = <<1,2>>)
Page == SortSeq(SelectSeq(held \o waiting,LAMBDA x: x[1] >= 2),LAMBDA a,b: a[1] < b[1])
PageSafety == /\ Len(held) <= 2
              /\ Len(waiting) = (IF s \in 2..5 THEN 1 ELSE 0)
              /\ (s \in 2..5 => Head(Page)[1] = 2)
              /\ (s = 4 => held = << <<5,1>>, <<3,2>> >>)
              /\ (s = 5 => Page = << <<2,1>>, <<3,2>>, <<4,1>> >>)
              /\ (s = 8 => held = <<>>)
Observations ==
    /\ (t > 0 => PrintT(<<1,t,Lookup(1),Lookup(2),Lookup(3)>>))
    /\ (e > 0 => PrintT(<<2,e,lost,pending,Head(history),history[Len(history)]>>))
    /\ (s > 0 => LET x == IF Page = <<>> THEN <<0,0>> ELSE Head(Page)
                 IN PrintT(<<3,s,Len(held)+Len(waiting),x[1],x[2],IF Len(Page)>1 THEN 1 ELSE 0,Len(waiting)>>))
=============================================================================
