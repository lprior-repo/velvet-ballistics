------------------------- MODULE IpcReporterQueue -------------------------
EXTENDS Naturals, Sequences, TLC
\* The writer holds one startup marker outside the queue. A release lets it
\* take exactly one queued line. Message identities are their producer steps.
VARIABLES first, earlyDrain, blocked, step, q, out, last, lost, action
vars == <<first,earlyDrain,blocked,step,q,out,last,lost,action>>
Init == /\ first \in {1,2} /\ earlyDrain \in 0..1 /\ blocked \in 0..1
        /\ step = 0 /\ q = <<>> /\ out = <<>> /\ last = 0
        /\ lost = 0 /\ action = 0
\* 1 peer, 2 dropped command, 3 unrestricted notice, 4/5 timed report,
\* 6 release writer, 7 close with blocked sink, 8 flush, 9 close normally.
Op(i) == CASE i = 1 -> first
           [] i \in {2,21} -> 4
           [] i \in {4,19,22} -> 5
           [] i = 20 \/ (i = 18 /\ earlyDrain = 1) -> 6
           [] i = 23 -> IF blocked = 1 THEN 7 ELSE 9
           [] i = 24 -> 8
           [] OTHER -> 3
Tick(i) == CASE i = 2 -> 249 [] i = 4 -> 250 [] i = 19 -> 500
             [] i = 21 -> 749 [] i = 22 -> 750 [] OTHER -> 0
Send(i,op) ==
    LET due == i = 1 \/ Tick(i) >= last + 250
        emit == op = 3 \/ due
    IN /\ last' = IF op # 3 /\ due THEN Tick(i) ELSE last
       /\ q' = IF emit /\ Len(q) < 16 THEN Append(q,i) ELSE q
       /\ lost' = IF emit /\ Len(q) = 16 THEN lost+1 ELSE lost
       /\ UNCHANGED out
Drain == /\ q # <<>> /\ out' = Append(out,Head(q)) /\ q' = Tail(q)
         /\ UNCHANGED <<last,lost>>
Flush == /\ out' = out \o q /\ q' = <<>> /\ UNCHANGED <<last,lost>>
Done == step = 23 + blocked
Next == IF Done THEN UNCHANGED vars ELSE
    LET i == step+1 op == Op(i)
    IN /\ step' = i /\ action' = op /\ UNCHANGED <<first,earlyDrain,blocked>>
       /\ CASE op <= 5 -> Send(i,op) [] op = 6 -> Drain
            [] op = 7 -> UNCHANGED <<q,out,last,lost>> [] OTHER -> Flush
Bound == Len(q) <= 16 /\ (step = 17 => Len(q) = 16)
Rate == /\ (step = 2 => q = <<1>>) /\ (step = 4 => q = <<1,3,4>>)
        /\ (step = 21 => last = 500 /\ 21 \notin {q[i] : i \in DOMAIN q})
Close == /\ (action = 7 => Len(q) = 16)
         /\ (Done => q = <<>> /\ lost = 2 - 2*earlyDrain /\ Len(out) = 17 + earlyDrain)
Observe == step = 0 \/ PrintT(<<first,earlyDrain,blocked,step,action,Tick(step),last,
                              Len(q),Len(out),IF out = <<>> THEN 0 ELSE out[Len(out)]>>)
=============================================================================
