---- MODULE EndedRuns ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* What a shard still knows about runs that are over. A client that stops such a
\* run hears that it is over, not that it never existed. The table holds as many
\* runs as the shard may have active ones; the oldest makes room for the newest.
\* A run that starts again under its old number leaves the table.
Runs == 1..4
Capacity == 2
Steps == 8

VARIABLES live, table, ended, path
vars == <<live, table, ended, path>>
Known == {table[i] : i \in DOMAIN table}

Init == live = {} /\ table = <<>> /\ ended = <<>> /\ path = <<>>

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Seen(r) == IF r \in live' THEN "L" ELSE IF \E i \in DOMAIN table' : table'[i] = r THEN "O" ELSE "U"
Step(op) == /\ Len(path) < Steps /\ path' = Append(path, op)
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o Seen(1) \o Seen(2) \o Seen(3) \o Seen(4))

\* Runs are alike, so a new number is always the lowest unused one.
Used(r) == r \in live \/ \E i \in DOMAIN ended : ended[i] = r
Start(r) == /\ r \notin live /\ Cardinality(live) < Capacity /\ \A lower \in 1..(r - 1) : Used(lower)
            /\ live' = live \cup {r} /\ table' = SelectSeq(table, LAMBDA other : other # r)
            /\ UNCHANGED ended /\ Step("start" \o ToString(r))
End(r) == /\ r \in live /\ live' = live \ {r}
          /\ table' = Append(IF Len(table) = Capacity THEN Tail(table) ELSE table, r)
          /\ ended' = Append(ended, r) /\ Step("kill" \o ToString(r))
Next == \E r \in Runs : Start(r) \/ End(r)
Spec == Init /\ [][Next]_vars

TypeOK == /\ live \subseteq Runs /\ Cardinality(live) <= Capacity
          /\ Len(table) <= Capacity /\ Cardinality(Known) = Len(table)

\* Told from the history of endings: a run is known as over until as many others
\* ended after it as the table holds.
After(r) == LET last == CHOOSE i \in DOMAIN ended : ended[i] = r /\ \A j \in DOMAIN ended : ended[j] = r => j <= i
            IN Len(ended) - last
NewestEndingsAreKnown ==
    \A r \in Runs \ live : (\E i \in DOMAIN ended : ended[i] = r) /\ After(r) < Capacity => r \in Known
\* No run is both going on and over, and none is over that never ended.
OverMeansOver == /\ live \cap Known = {} /\ \A r \in Known : \E i \in DOMAIN ended : ended[i] = r
====
