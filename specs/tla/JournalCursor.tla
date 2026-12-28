---- MODULE JournalCursor ----
EXTENDS Naturals, Sequences, TLC

\* The place where the next row of a run goes. The shard keeps it beside the run
\* attempt and the bytes that commands were charged, and moves all three only
\* after the journal took the rows. The memory journal and the queue hold four
\* rows and refuse more. The file takes any number, but no row twice: a shard that
\* was started again and does not know its place is refused. Its place is seeded
\* from the rows. The admission brings the inputs of the run along with its two rows.
\* The queue is written out to the file (`flushed` rows of it so far), and a restart
\* loses what still waited. Only the strict file answers behind a sync: `safe` rows
\* outlive a power loss, and the others do so only by luck.
\* TLC follows one shortest path into every state.
Kinds == {"memory", "queued", "journaled", "strict"}
Capacity == 4

VARIABLES kind, rows, flushed, safe, cursor, attempt, charged, written, path, reply
vars == <<kind, rows, flushed, safe, cursor, attempt, charged, written, path, reply>>

Init == /\ kind \in Kinds /\ rows = <<>> /\ cursor = 0 /\ attempt = 1 /\ charged = 0
        /\ flushed = 0 /\ safe = 0 /\ written = 0 /\ path = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
RECURSIVE Digits(_)
Digits(numbers) == IF numbers = <<>> THEN "" ELSE ToString(Head(numbers)) \o Digits(Tail(numbers))
InFile(r, f) == CASE kind = "memory" -> 0 [] kind = "queued" -> f [] OTHER -> Len(r)
Step(op) == /\ path' = Append(IF path = <<>> THEN <<kind>> ELSE path, op) /\ UNCHANGED kind
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o reply' \o "|" \o Digits(rows') \o "|"
                      \o ToString(cursor') \o "|" \o ToString(charged') \o "|"
                      \o (IF safe' = InFile(rows', flushed') THEN "synced" ELSE "loose"))
Keep(why) == reply' = why /\ UNCHANGED <<rows, flushed, safe, cursor, attempt, charged, written>>

\* `cost` rows of the batch are charged to the run: all of a command, none of the others.
Write(count, cost) ==
    IF kind \in {"memory", "queued"} /\ Len(rows) - flushed + count > Capacity THEN Keep("Full")
    ELSE IF cursor < Len(rows) THEN Keep("Duplicate")
    ELSE /\ rows' = rows \o [i \in 1..count |-> attempt] /\ cursor' = cursor + count
         /\ safe' = (IF kind = "strict" THEN Len(rows') ELSE safe)
         /\ charged' = charged + cost /\ written' = written + count /\ reply' = "Ok" /\ UNCHANGED <<flushed, attempt>>
\* The queue would find a row twice only when it writes it. Recovery seeds a shard
\* before it runs, so the queue is never offered one.
Append1(op, count, cost) == /\ Len(rows) + count <= Capacity + 1 /\ (kind = "queued" => cursor = Len(rows))
                            /\ Write(count, cost) /\ Step(op)

\* A second attempt and a restart need rows that outlive the shard.
Durable == kind # "memory"
Retry == Durable /\ cursor = Len(rows) /\ attempt = 1 /\ attempt' = 2 /\ reply' = "Ok" /\ UNCHANGED <<rows, flushed, safe, cursor, charged, written>> /\ Step("attempt")
Flush == /\ kind = "queued" /\ flushed < Len(rows) /\ flushed' = Len(rows) /\ reply' = "Ok"
         /\ UNCHANGED <<rows, safe, cursor, attempt, charged, written>> /\ Step("flush")
Restart == /\ Durable /\ rows # <<>> /\ cursor = Len(rows) /\ cursor' = 0 /\ attempt' = 1 /\ charged' = 0
           /\ rows' = SubSeq(rows, 1, InFile(rows, flushed)) /\ written' = Len(rows')
           /\ reply' = "Ok" /\ UNCHANGED <<flushed, safe>> /\ Step("restart")
\* Recovery reads the place and the attempt from the rows.
Seed == /\ cursor < Len(rows) /\ cursor' = Len(rows) /\ attempt' = rows[Len(rows)]
        /\ reply' = "Ok" /\ UNCHANGED <<rows, flushed, safe, charged, written>> /\ Step("seed")
Next == \/ Append1("one", 1, 0) \/ Append1("two", 2, 0) \/ Append1("pair", 2, 0)
        \/ (rows = <<>> /\ attempt = 1 /\ Append1("admit", 2, 0))
        \/ Append1("command", 1, 1) \/ Append1("record", 2, 2)
        \/ (Keep("Over") /\ Step("command-over")) \/ (Keep("Mixed") /\ Step("mixed"))
        \/ Retry \/ Restart \/ Seed \/ Flush
Spec == Init /\ [][Next]_vars
Seen == <<kind, rows, flushed, safe, cursor, attempt, charged>>

TypeOK == Len(rows) <= Capacity + 1 /\ cursor \in 0..Len(rows) /\ attempt \in 1..2 /\ charged \in Nat
\* Of the four journals only this one may tell a client that a row outlives a power loss.
StrictIsSynced == safe = (IF kind = "strict" THEN Len(rows) ELSE 0)
\* Every accepted row is in the journal once, whatever was refused in between.
NothingTwice == Len(rows) = written
\* The shard knows the next free place, or it is new and has to be told.
KnowsItsPlace == cursor = Len(rows) \/ (cursor = 0 /\ attempt = 1 /\ charged = 0)
AttemptsNeverFall == \A i, j \in DOMAIN rows : i < j => rows[i] <= rows[j]
RefusedChangesNothing == [][reply' \in {"Full", "Duplicate", "Over", "Mixed"} /\ path' # path
                              => UNCHANGED <<rows, cursor, attempt, charged>>]_vars
\* What a command is charged is what it wrote.
ChargedIsWritten == [][reply' = "Ok" /\ path' # path /\ path'[Len(path')] \in {"command", "record"}
                         => charged' - charged = Len(rows') - Len(rows)]_vars
====
