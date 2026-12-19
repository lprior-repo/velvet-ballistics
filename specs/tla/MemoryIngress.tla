---- MODULE MemoryIngress ----
EXTENDS Naturals, Sequences, TLC
CONSTANTS Capacity, MaxPayload
ASSUME Capacity = 2 /\ MaxPayload = 2

Sizes == [A |-> 2, B |-> 1, C |-> 0, X |-> 3]
Put(who, item) == <<"Submit", who, item>>
Drain == <<"Drain", "owner", "-">>
Compete(x, y) == <<x, y, Put("owner", "C"), Drain, Drain, Drain>>
Last(x, y) == <<Put("owner", "C"), x, y, Drain, Drain, Drain>>
Programs == [Boundary |-> <<Drain, Put("owner", "A"), Put("producer", "X"), Put("producer", "B"),
                           Put("clone", "C"), Drain, Put("clone", "C"), Drain, Drain, Drain>>,
             CompeteAB |-> Compete(Put("producer", "A"), Put("clone", "B")),
             CompeteBA |-> Compete(Put("clone", "B"), Put("producer", "A")),
             DisconnectDrain |-> <<Put("owner", "A"), <<"DropProducers", "producer", "-">>,
                                   <<"DisconnectSender", "owner", "-">>, Drain, Drain, Put("owner", "B")>>,
             LastAB |-> Last(Put("producer", "A"), Put("clone", "B")),
             LastBA |-> Last(Put("clone", "B"), Put("producer", "A")),
             OwnerDrop |-> <<Put("owner", "A"), <<"DropOwner", "owner", "-">>,
                             Put("producer", "B"), Put("clone", "C")>>]
VARIABLES scenario, turn, queue, prior, accepted, received, discarded, owner, producers, connected, result
vars == <<scenario, turn, queue, prior, accepted, received, discarded, owner, producers, connected, result>>
Init == /\ scenario \in DOMAIN Programs /\ turn = 0 /\ queue = <<>> /\ prior = <<>>
        /\ accepted = <<>> /\ received = <<>> /\ discarded = <<>>
        /\ owner = TRUE /\ producers = TRUE /\ connected = TRUE /\ result = "Init"
Done == turn = Len(Programs[scenario])
Submit(item) == IF Sizes[item] > MaxPayload THEN "PayloadTooLarge" ELSE IF ~connected THEN "Disconnected"
                ELSE IF Len(queue) = Capacity THEN "Full" ELSE "Ok"
Receive == IF queue # <<>> THEN Head(queue) ELSE IF connected THEN "Empty" ELSE "Disconnected"
Code(q) == CASE q = <<>> -> "-" [] Len(q) = 1 -> q[1] [] Len(q) = 2 -> q[1] \o q[2]
Step == /\ ~Done /\ UNCHANGED scenario /\ prior' = queue /\ turn' = turn + 1
        /\ LET ev == Programs[scenario][turn + 1]
               op == ev[1]
               item == ev[3]
               sent == op = "Submit" /\ result' = "Ok"
               took == op = "Drain" /\ queue # <<>>
           IN /\ IF ev[2] = "owner" THEN owner ELSE producers
              /\ result' = CASE op = "Submit" -> Submit(item) [] op = "Drain" -> Receive [] OTHER -> "Dropped"
              /\ owner' = (owner /\ op # "DropOwner")
              /\ producers' = (producers /\ op # "DropProducers")
              /\ connected' = (connected /\ owner' /\ op # "DisconnectSender")
              /\ accepted' = IF sent THEN Append(accepted,item) ELSE accepted
              /\ received' = IF took THEN Append(received,Head(queue)) ELSE received
              /\ discarded' = IF op = "DropOwner" THEN queue ELSE discarded
              /\ queue' = CASE sent -> Append(queue,item) [] took -> Tail(queue) [] ~owner' -> <<>> [] OTHER -> queue
              /\ PrintT("VBROW:" \o scenario \o "|" \o (IF turn' < 10 THEN "0" ELSE "") \o ToString(turn')
                     \o "|" \o op \o "|" \o ev[2] \o "|" \o item \o "|" \o result' \o "|" \o Code(queue')
                     \o "|" \o (IF owner' THEN "live" ELSE "gone") \o "|" \o (IF connected' THEN "open" ELSE "closed"))
Next == Step \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)
TypeOK == /\ scenario \in DOMAIN Programs /\ turn \in 0..Len(Programs[scenario])
          /\ owner \in BOOLEAN /\ producers \in BOOLEAN /\ connected \in BOOLEAN
          /\ queue \in Seq({"A","B","C"}) /\ (connected => owner) /\ (~owner => queue = <<>>)
Bounds == Len(queue) <= Capacity
Conservation == accepted = received \o queue \o discarded
RefusalAtomic == result \in {"Disconnected","Empty","Full","PayloadTooLarge"} => queue = prior
Progress == <>Done
====
