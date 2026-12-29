---- MODULE LifecycleNetwork ----
EXTENDS Naturals, Sequences, TLC
VARIABLES winner, pc, durable, net, refuseFirst
v == <<winner, pc, durable, net, refuseFirst>>
C == INSTANCE ControlInventory WITH layer <- "Journal", owner <- "Lifecycle", live <- durable
Other == IF winner = "Cancel" THEN "Answer" ELSE "Cancel"
Plan == <<"Partition", "Send", "Timeout", "Repair", "Hold", "Send", "Timeout",
          "Release", "BlockReply", "Receive", "Apply", "Reply", "Timeout", "HealReply",
          "Send", "Receive", "Apply", "Reply", "Ack", "Send", "Receive", "Apply", "Reply", "Ack", "Reopen">>
Empty == "None"
Init == /\ winner \in {"Answer", "Cancel"}
        /\ refuseFirst \in BOOLEAN
        /\ pc = 1 /\ durable = "WaitingAnswer"
        /\ net = [link |-> "Up", sent |-> Empty, request |-> Empty, result |-> Empty, ack |-> Empty]
Input == IF pc \in {2,20} THEN Other ELSE winner
Scenario == IF refuseFirst THEN winner \o "Refused" ELSE winner
Result == CASE refuseFirst /\ pc = 11 -> "WriteFailure"
            [] durable = "Active" /\ net.request = "Answer" -> "Duplicate"
            [] OTHER -> C!JournalResult(durable,net.request)
Detail(op) == CASE op = "Send" -> Input
                [] op = "Receive" -> net.sent
                [] op = "Apply" -> Result
                [] op = "Reply" -> net.result
                [] op = "Ack" -> net.ack
                [] OTHER -> Empty
Transfer(op) == CASE op = "Partition" -> [net EXCEPT !.link = "Down"]
                  [] op = "Hold" -> [net EXCEPT !.link = "Held"]
                  [] op = "BlockReply" -> [net EXCEPT !.link = "NoReply"]
                  [] op \in {"Repair", "Release", "HealReply"} -> [net EXCEPT !.link = "Up"]
                  [] op = "Send" -> [net EXCEPT !.sent = IF net.link = "Down" THEN Empty ELSE Input]
                  [] op = "Receive" -> [net EXCEPT !.request = net.sent, !.sent = Empty]
                  [] op = "Apply" -> [net EXCEPT !.result = Result, !.request = Empty]
                  [] op = "Reply" -> [net EXCEPT !.ack = IF net.link = "NoReply" THEN Empty ELSE net.result,
                                                  !.result = Empty]
                  [] op = "Ack" -> [net EXCEPT !.ack = Empty]
                  [] OTHER -> net
Ready(op) == CASE op = "Receive" -> net.sent # Empty /\ net.link \in {"Up", "NoReply"}
               [] op = "Apply" -> net.request # Empty
               [] op = "Reply" -> net.result # Empty
               [] op = "Ack" -> net.ack # Empty
               [] op = "Timeout" -> net.ack = Empty /\ (net.sent = Empty \/ net.link = "Held")
               [] OTHER -> TRUE
\* A tagged string leaves the six-column control inventory tuples unchanged.
ApplyEffects(req, outcome, changed) ==
    LET kind == IF req = "Answer" THEN "AppendRunAnswered" ELSE "AppendRunCancelled"
        attempt == "journal.append:" \o kind
    IN "journal.execute:" \o req \o "|" \o
       (CASE changed -> attempt \o "|journal.commit:" \o kind \o "|journal.durable_state.changed"
          [] outcome = "WriteFailure" -> attempt \o "|journal.refuse:" \o kind
          [] OTHER -> "journal.decision:" \o outcome)
PrintEffects(op, effects) ==
    PrintT("NetworkFX " \o Scenario \o " E" \o ToString(pc) \o " " \o op \o " " \o effects)

Advance == /\ pc < Len(Plan)
           /\ LET op == Plan[pc] IN
              /\ Ready(op)
              /\ net' = Transfer(op)
              /\ durable' = IF op = "Apply" THEN C!JournalNext(durable,Result) ELSE durable
              /\ PrintT(<<Scenario,"E" \o ToString(pc),op,Detail(op),durable,durable'>>)
              /\ IF op = "Apply"
                    THEN PrintEffects(op,ApplyEffects(net.request,Result,durable # durable'))
                    ELSE TRUE
           /\ pc' = pc + 1 /\ UNCHANGED <<winner, refuseFirst>>
Reopen == /\ pc = Len(Plan)
          /\ Plan[pc] = "Reopen"
          /\ PrintT(<<Scenario,"E" \o ToString(pc),"Reopen",Empty,durable,durable>>)
          /\ PrintEffects("Reopen","journal.reopen")
          /\ pc' = pc + 1 /\ UNCHANGED <<winner, durable, net, refuseFirst>>
Next == Advance \/ Reopen \/ (pc > Len(Plan) /\ UNCHANGED v)
Spec == Init /\ [][Next]_v /\ WF_v(Advance) /\ WF_v(Reopen)
\* The winner resolves the Ask once. A later Cancel can still stop an
\* answered, active run. Only the opposite order makes the loser stale.
Committed == IF winner = "Answer" /\ pc <= 22 THEN "Active" ELSE "Cancelled"
OneWinner == durable = IF pc <= (IF refuseFirst THEN 17 ELSE 11) THEN "WaitingAnswer" ELSE Committed
ReplySafety == /\ (net.ack # Empty => durable = Committed)
               /\ (pc = 19 => net.ack = IF refuseFirst THEN C!JournalResult("WaitingAnswer",winner) ELSE "Duplicate")
               /\ (pc = 24 => net.ack = IF winner = "Answer" THEN "AppendRunCancelled" ELSE "Stale")
               /\ (pc = 13 => net.ack = Empty)
Drained == <> (pc > Len(Plan) /\ net = [link |-> "Up", sent |-> Empty, request |-> Empty,
                                        result |-> Empty, ack |-> Empty])
====
