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
Result == IF refuseFirst /\ pc = 11 THEN "WriteFailure" ELSE C!JournalResult(durable,net.request)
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
ApplyEvent(request) == IF request = "Answer" THEN "AppendRunAnswered" ELSE "AppendRunCancelled"
EffectsText(op,detail,request,durableChanged) ==
    CASE op = "Partition" -> "network.partition"
      [] op = "Repair" -> "network.repair"
      [] op = "Hold" -> "network.hold"
      [] op = "Release" -> "network.release"
      [] op = "BlockReply" -> "network.block_reply"
      [] op = "HealReply" -> "network.heal_reply"
      [] op = "Timeout" -> "timer.timeout"
      [] op = "Send" -> "network.send:" \\o detail
      [] op = "Receive" -> "network.receive:" \\o detail
      [] op = "Apply" /\ durableChanged -> "journal.execute:" \\o request \\o
          "|journal.append:" \\o detail \\o "|journal.commit:" \\o detail \\o
          "|journal.durable_state.changed"
      [] op = "Apply" /\ detail = "WriteFailure" -> "journal.execute:" \\o request \\o
          "|journal.append:" \\o ApplyEvent(request) \\o "|journal.refuse:" \\o ApplyEvent(request)
      [] op = "Apply" -> "journal.execute:" \\o request \\o "|journal.decision:" \\o detail
      [] op = "Reply" -> "network.reply:" \\o detail
      [] op = "Ack" -> "network.ack:" \\o detail
      [] op = "Reopen" -> "journal.reopen"
EffectColumn(op,detail,request,durableChanged) ==
    IF op \in {"Apply", "Reopen"}
    THEN "#" \o EffectsText(op,detail,request,durableChanged)
    ELSE ""
Advance == /\ pc < Len(Plan)
           /\ LET op == Plan[pc] IN
              /\ Ready(op)
              /\ net' = Transfer(op)
              /\ durable' = IF op = "Apply" THEN C!JournalNext(durable,Result) ELSE durable
              /\ PrintT(<<Scenario,"E" \o ToString(pc),op,Detail(op),durable,
                         durable' \o EffectColumn(op,Detail(op),net.request,durable # durable')>>)
           /\ pc' = pc + 1 /\ UNCHANGED <<winner, refuseFirst>>
Reopen == /\ pc = Len(Plan)
          /\ Plan[pc] = "Reopen"
          /\ PrintT(<<Scenario,"E" \o ToString(pc),"Reopen",Detail("Reopen"),durable,
                     durable \o EffectColumn("Reopen","None","None",FALSE)>>)
          /\ pc' = pc + 1 /\ UNCHANGED <<winner, durable, net, refuseFirst>>
Next == Advance \/ Reopen \/ (pc > Len(Plan) /\ UNCHANGED v)
Spec == Init /\ [][Next]_v /\ WF_v(Advance) /\ WF_v(Reopen)

ReopenCompletes == <> (pc > Len(Plan))
Committed == IF winner = "Answer" THEN "Completed" ELSE "Cancelled"
OneWinner == durable = IF pc <= (IF refuseFirst THEN 17 ELSE 11) THEN "WaitingAnswer" ELSE Committed
ReplySafety == /\ (net.ack # Empty => durable = Committed)
               /\ (pc = 19 => net.ack = IF refuseFirst THEN C!JournalResult("WaitingAnswer",winner) ELSE "Duplicate")
               /\ (pc = 24 => net.ack = "Stale")
               /\ (pc = 13 => net.ack = Empty)
Drained == <> (pc > Len(Plan) /\ net = [link |-> "Up", sent |-> Empty, request |-> Empty,
                                        result |-> Empty, ack |-> Empty])
====
