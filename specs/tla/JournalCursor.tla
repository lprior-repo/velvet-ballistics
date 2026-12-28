---- MODULE JournalCursor ----
EXTENDS Naturals, Sequences, TLC

\* The place where the next row of a run goes. The shard keeps it beside the run
\* attempt and the bytes that commands were charged, and moves all three only
\* after the journal took the rows. The memory journal and the queue hold four
\* rows and refuse more. The file takes any number, but no row twice: a shard that
\* was started again and does not know its place is refused. Its place is seeded
\* from the rows. The admission brings the inputs of the run along with its two rows.
\* TLC follows one shortest path into every state.
Kinds == {"memory", "queued", "journaled", "strict"}
Capacity == 4

VARIABLES kind, rows, cursor, attempt, charged, written, path, reply
vars == <<kind, rows, cursor, attempt, charged, written, path, reply>>

Init == /\ kind \in Kinds /\ rows = <<>> /\ cursor = 0 /\ attempt = 1 /\ charged = 0
        /\ written = 0 /\ path = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
RECURSIVE Digits(_)
Digits(numbers) == IF numbers = <<>> THEN "" ELSE ToString(Head(numbers)) \o Digits(Tail(numbers))
Step(op) == /\ path' = Append(IF path = <<>> THEN <<kind>> ELSE path, op) /\ UNCHANGED kind
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o reply' \o "|" \o Digits(rows') \o "|"
                      \o ToString(cursor') \o "|" \o ToString(charged'))
Keep(why) == reply' = why /\ UNCHANGED <<rows, cursor, attempt, charged, written>>

\* `cost` rows of the batch are charged to the run: all of a command, none of the others.
Write(count, cost) ==
    IF kind \in {"memory", "queued"} /\ Len(rows) + count > Capacity THEN Keep("Full")
    ELSE IF cursor < Len(rows) THEN Keep("Duplicate")
    ELSE /\ rows' = rows \o [i \in 1..count |-> attempt] /\ cursor' = cursor + count
         /\ charged' = charged + cost /\ written' = written + count /\ reply' = "Ok" /\ UNCHANGED attempt
Append1(op, count, cost) == Len(rows) + count <= Capacity + 1 /\ Write(count, cost) /\ Step(op)

\* A second attempt and a restart need rows that outlive the shard.
Durable == kind \in {"journaled", "strict"}
Retry == Durable /\ cursor = Len(rows) /\ attempt = 1 /\ attempt' = 2 /\ reply' = "Ok" /\ UNCHANGED <<rows, cursor, charged, written>> /\ Step("attempt")
Restart == /\ Durable /\ rows # <<>> /\ cursor = Len(rows) /\ cursor' = 0 /\ attempt' = 1 /\ charged' = 0
           /\ reply' = "Ok" /\ UNCHANGED <<rows, written>> /\ Step("restart")
Seed == /\ cursor < Len(rows) /\ cursor' = Len(rows) /\ attempt' = rows[Len(rows)]
        /\ reply' = "Ok" /\ UNCHANGED <<rows, charged, written>> /\ Step(IF attempt' = 2 THEN "seed2" ELSE "seed")
Next == \/ Append1("one", 1, 0) \/ Append1("two", 2, 0) \/ Append1("pair", 2, 0)
        \/ (rows = <<>> /\ attempt = 1 /\ Append1("admit", 2, 0))
        \/ Append1("command", 1, 1) \/ Append1("record", 2, 2)
        \/ (Keep("Over") /\ Step("command-over")) \/ (Keep("Mixed") /\ Step("mixed"))
        \/ Retry \/ Restart \/ Seed
Spec == Init /\ [][Next]_vars
Seen == <<kind, rows, cursor, attempt, charged>>

TypeOK == Len(rows) <= Capacity + 1 /\ cursor \in 0..Len(rows) /\ attempt \in 1..2 /\ charged \in Nat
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
