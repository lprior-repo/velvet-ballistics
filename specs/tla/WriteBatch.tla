---- MODULE WriteBatch ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* One batch of a writer that shares the journal with another writer. The batch
\* gathers a blob, an entry of the action index, the removal of that entry and an
\* event; a row that cannot be stored spoils it. The other writer can take the
\* key of the event first. A commit writes all of the batch or none of it.
\* TLC follows one shortest path into every state and prints every step out of it.
Puts == {"blob", "index", "unindex", "event"}
Bad == {"bad-blob", "bad-index", "bad-unindex", "bad-header"}

VARIABLES staged, spoiled, disk, others, path, reply
vars == <<staged, spoiled, disk, others, path, reply>>
Empty == [blob |-> FALSE, index |-> FALSE, event |-> FALSE]

Init == /\ staged = <<>> /\ spoiled = FALSE /\ others = FALSE /\ path = <<>> /\ reply = "-"
        /\ disk \in {Empty, [Empty EXCEPT !.index = TRUE]}

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Flag(b, code) == IF b THEN code ELSE "-"
Start == IF path = <<>> THEN (IF disk.index THEN <<"indexed">> ELSE <<"empty">>) ELSE path
Step(op) == /\ path' = Append(Start, op)
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o reply' \o "|" \o Flag(disk'.blob, "B")
                      \o Flag(disk'.index, "A") \o Flag(disk'.event, "E"))
Keep(why) == reply' = why /\ UNCHANGED <<disk, others>>
Fresh == staged' = <<>> /\ spoiled' = FALSE

Count(op) == Cardinality({i \in DOMAIN staged : staged[i] = op})
Put(op) == /\ Count(op) = 0
           /\ IF op = "event" /\ disk.event
              THEN Keep("Duplicate") /\ spoiled' = TRUE /\ UNCHANGED staged
              ELSE Keep("Ok") /\ staged' = Append(staged, op) /\ UNCHANGED spoiled
           /\ Step(op)
Spoil(op) == ~spoiled /\ Keep("Invalid") /\ spoiled' = TRUE /\ UNCHANGED staged /\ Step(op)
Other == /\ ~others /\ ~disk.event /\ others' = TRUE /\ reply' = "Ok"
         /\ disk' = [disk EXCEPT !.event = TRUE] /\ UNCHANGED <<staged, spoiled>> /\ Step("other")

RECURSIVE Apply(_, _)
Apply(d, ops) == IF ops = <<>> THEN d
                 ELSE Apply(CASE Head(ops) = "blob" -> [d EXCEPT !.blob = TRUE]
                              [] Head(ops) = "index" -> [d EXCEPT !.index = TRUE]
                              [] Head(ops) = "unindex" -> [d EXCEPT !.index = FALSE]
                              [] OTHER -> [d EXCEPT !.event = TRUE], Tail(ops))
Commit == /\ Fresh
          /\ IF spoiled THEN Keep("Aborted")
             ELSE IF Count("event") = 1 /\ disk.event THEN Keep("Duplicate")
             ELSE reply' = "Ok" /\ disk' = Apply(disk, staged) /\ UNCHANGED others
          /\ Step("commit")
Refuse == /\ ~spoiled /\ ~(Count("event") = 1 /\ disk.event) /\ Fresh /\ Keep("Failed") /\ Step("refuse")
Next == (\E op \in Puts : Put(op)) \/ (\E op \in Bad : Spoil(op)) \/ Other \/ Commit \/ Refuse
Spec == Init /\ [][Next]_vars
Marks == SelectSeq(staged, LAMBDA op : op \in {"index", "unindex"})
Seen == <<Marks, {staged[i] : i \in DOMAIN staged}, spoiled, disk, others>>

TypeOK == Len(staged) <= 4 /\ spoiled \in BOOLEAN
Did(op) == path' # path /\ path'[Len(path')] = op
\* Nothing of a batch is seen before its commit says so.
OnlyACommitWrites == [][disk' # disk => reply' = "Ok" /\ (Did("commit") \/ Did("other"))]_vars
\* A batch that refused one row does not write the others.
SpoiledWritesNothing == [][Did("commit") /\ spoiled => reply' # "Ok" /\ disk' = disk]_vars
\* Of an entry and its removal in one batch the later one counts.
LastWordCounts ==
    [][Did("commit") /\ reply' = "Ok" =>
         disk'.index = (IF Marks = <<>> THEN disk.index ELSE Marks[Len(Marks)] = "index")]_vars
\* An event that another writer stored is not written over.
FirstWriterWins == [][Did("commit") /\ disk.event /\ Count("event") = 1 => reply' # "Ok"]_vars
====
