---- MODULE RunIsolation ----
EXTENDS Naturals, Sequences, TLC

\* Three runs on one shard, each suspended on its own action. Clients complete,
\* fail or cancel them over the socket in any order and the shard serves one
\* command a tick. A command for a run that is over by then changes nothing.
Runs == 1..3
Kinds == {"finish", "fail", "cancel"}
Commands == 3
Outcome(kind) == CASE kind = "finish" -> "Finished" [] kind = "fail" -> "Failed" [] OTHER -> "Cancelled"

VARIABLES state, queue, sent, first, path, reply
vars == <<state, queue, sent, first, path, reply>>

Init == /\ state = [r \in Runs |-> "Open"] /\ queue = <<>> /\ sent = 0
        /\ first = [r \in Runs |-> "-"] /\ path = "" /\ reply = "-"

Code(s) == CASE s = "Open" -> "O" [] s = "Finished" -> "S" [] s = "Failed" -> "F" [] OTHER -> "C"
Step(op) == /\ path' = (IF path = "" THEN op ELSE path \o "," \o op)
            /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|"
                      \o Code(state'[1]) \o Code(state'[2]) \o Code(state'[3]))

\* Runs are alike, so only the lowest untouched run is addressed next. A run gets
\* at most two commands.
Fresh(r) == first[r] = "-" => \A lower \in 1..(r - 1) : first[lower] # "-"
Queued(r) == {i \in DOMAIN queue : queue[i].run = r}
Send(r, kind) ==
    /\ sent < Commands /\ state[r] = "Open" /\ Fresh(r) /\ Queued(r) \in SUBSET {1}
    /\ sent' = sent + 1 /\ queue' = Append(queue, [run |-> r, kind |-> kind])
    /\ first' = [first EXCEPT ![r] = IF @ = "-" THEN kind ELSE @]
    /\ reply' = "Accepted" /\ UNCHANGED state
    /\ Step(kind \o ToString(r))
Tick == /\ queue # <<>> /\ queue' = Tail(queue)
        /\ LET command == Head(queue) IN
           state' = IF state[command.run] = "Open"
                    THEN [state EXCEPT ![command.run] = Outcome(command.kind)] ELSE state
        /\ reply' = "Ok" /\ UNCHANGED <<sent, first>> /\ Step("tick")

Next == Tick \/ \E r \in Runs, kind \in Kinds : Send(r, kind)
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ state \in [Runs -> {"Open", "Finished", "Failed", "Cancelled"}]
          /\ Len(queue) <= Commands /\ sent \in 0..Commands

\* What happens to a run is told by the commands that named it: the first one
\* decides, and one that never came leaves the run open. The other runs of the
\* shard do not appear in this statement.
OthersDoNotMatter ==
    \A r \in Runs : state[r] # "Open" => first[r] # "-" /\ state[r] = Outcome(first[r])
AcceptedCommandIsServed ==
    \A r \in Runs : first[r] # "-" /\ Queued(r) = {} => state[r] # "Open"
EveryCommandedRunEnds == \A r \in Runs : first[r] # "-" ~> state[r] # "Open"
====
