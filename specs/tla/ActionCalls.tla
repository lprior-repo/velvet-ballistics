---- MODULE ActionCalls ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* A loop of two or three passes calls an action in step 1. When the call fails for good, the
\* error handler in step 2 calls the same action under the same sequence number. A call
\* that fails is tried again in the same batch, or after a delay (wait = TRUE). The server
\* can die. A run can also have begun under an older release ("old"), and at any time this
\* release takes over its journal ("upgrade") and goes on with whatever is still open.
\* Every pass of the loop is a new call and has all the attempts of its step. An older release
\* counted the attempts of a step for the whole run: a pass began with the attempt that the
\* step had reached before, so a retry in one pass was one retry less in every later pass.
\* It also made keys without the step.
\* The provider sees nothing but the key, and the budget of the run is charged by what the
\* shard counts. Such an older release also counted each action step once in the budget,
\* and the run goes on through every pass and every retry all the same. TLC follows one shortest path into every state.
CONSTANTS NewPasses, OldPasses, Attempts

VARIABLES began, release, wait, phase, pass, seq, step, reached, journal, tickets, cost, crashed, path
vars == <<began, release, wait, phase, pass, seq, step, reached, journal, tickets, cost, crashed, path>>

\* One pass more for a run that the older release drove through a pass or two.
Passes == IF began = "old" /\ ~wait THEN OldPasses ELSE NewPasses
Key(form, s, q) == IF form = "old" THEN <<"old", 0, q>> ELSE <<"step", s, q>>
Last(j) == j[Len(j)]
SameCall(a, b) == a.step = b.step /\ a.seq = b.seq
Row(s, q, a, form, key) == [step |-> s, seq |-> q, attempt |-> a, release |-> form, key |-> key]

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
KeyClass(j, i) == CHOOSE k \in 1..i : j[k].key = j[i].key
                                     /\ \A m \in 1..(k - 1) : j[m].key # j[i].key
RECURSIVE Classes(_, _)
Classes(j, i) == IF i > Len(j) THEN "" ELSE ToString(KeyClass(j, i)) \o Classes(j, i + 1)
Ticket(j) == ToString(Last(j).step) \o "." \o ToString(Last(j).seq) \o "." \o ToString(Last(j).attempt)
\* The ticket that is out, the rows of all tickets by key, and what the shard has counted.
Step(op) == /\ path' = Append(path, op) /\ UNCHANGED <<began, wait>>
            /\ PrintT("VBROW:" \o began \o (IF wait THEN "-wait:" ELSE "-now:") \o Text(path') \o "|" \o phase' \o "|"
                      \o (IF phase' = "Acting" THEN Ticket(journal') ELSE "-") \o "|" \o Classes(journal', 1) \o "|"
                      \o (IF phase' \in {"Finished", "Failed"} THEN "-"
                          ELSE ToString(tickets') \o "|" \o ToString(cost')))

Init == /\ began \in {"old", "new"} /\ release = began /\ wait \in BOOLEAN /\ phase = "Acting" /\ pass = 1 /\ seq = 0 /\ step = 1 /\ reached = <<1, 0>>
        /\ journal = <<Row(1, 0, 1, began, Key(began, 1, 0))>> /\ tickets = 1 /\ cost = 1
        /\ crashed = FALSE /\ path = <<>>

Out(row) == phase' = "Acting" /\ journal' = Append(journal, row) /\ cost' = cost + 1
Issue(s, q) ==
    LET a == IF release = "new" \/ reached[s] = 0 THEN 1 ELSE reached[s] IN
    /\ step' = s /\ seq' = q /\ reached' = [reached EXCEPT ![s] = a] /\ tickets' = tickets + 1
    /\ Out(Row(s, q, a, release, Key(release, s, q)))
\* A retry carries the key of the attempt that failed, whatever release made it.
Retry ==
    /\ reached' = [reached EXCEPT ![step] = @ + 1] /\ Out([Last(journal) EXCEPT !.attempt = @ + 1])
    /\ UNCHANGED <<seq, step, tickets>>
Idle == UNCHANGED <<pass, seq, step, reached, journal, tickets, cost>>

Complete ==
    /\ phase = "Acting" /\ UNCHANGED <<release, crashed>>
    /\ IF pass = Passes THEN phase' = "Finished" /\ Idle
       ELSE pass' = pass + 1 /\ Issue(1, seq + 1)
    /\ Step("complete")
Fail ==
    /\ phase = "Acting" /\ UNCHANGED <<release, crashed>>
    /\ IF reached[step] < Attempts THEN IF wait THEN phase' = "Waiting" /\ Idle
                                        ELSE UNCHANGED pass /\ Retry
       ELSE IF step = 1 THEN UNCHANGED pass /\ Issue(2, seq)
       ELSE phase' = "Failed" /\ Idle
    /\ Step("fail")
Fire == /\ phase = "Waiting" /\ UNCHANGED <<release, pass, crashed>> /\ Retry /\ Step("fire")
\* Only the journal is left, and the count and the open call come back from it.
Crash == /\ release = "new" /\ phase \in {"Acting", "Waiting"} /\ ~crashed /\ crashed' = TRUE
         /\ UNCHANGED <<release, phase>> /\ Idle /\ Step("crash")
Upgrade == /\ release = "old" /\ phase \in {"Acting", "Waiting"} /\ release' = "new"
           /\ UNCHANGED <<phase, crashed>> /\ Idle /\ Step("upgrade")
Over == phase \in {"Finished", "Failed"} /\ UNCHANGED vars
Next == Complete \/ Fail \/ Fire \/ Crash \/ Upgrade \/ Over
Spec == Init /\ [][Next]_vars
Seen == <<began, release, wait, phase, pass, seq, step, reached, journal, tickets, cost, crashed>>

TypeOK == /\ {began, release} \subseteq {"old", "new"} /\ wait \in BOOLEAN /\ phase \in {"Acting", "Waiting", "Finished", "Failed"}
          /\ pass \in 1..Passes /\ seq \in 0..Passes /\ step \in 1..2 /\ reached \in [1..2 -> 0..Attempts]
          /\ tickets \in Nat /\ cost \in Nat /\ Len(journal) \in 1..(2 * Passes * Attempts)
Entries == {journal[i] : i \in 1..Len(journal)}
\* What a provider sees: one key is one call, unless an older release began both calls.
OneKeyOneCall == \A a, b \in Entries :
    (a.release = "new" \/ b.release = "new") => (a.key = b.key <=> SameCall(a, b))
RetriesKeepTheirKey == \A a, b \in Entries : SameCall(a, b) => a.key = b.key
TicketsAreCalls == tickets = Cardinality({<<e.step, e.seq>> : e \in Entries})
CostIsDispatches == cost = Len(journal)
\* A call that this release began is numbered from 1, and it is given up only behind its last
\* attempt: for the handler, which goes on under its number, or for the end of the run.
Attempted(e) == {o \in Entries : SameCall(o, e)}
Ours == {e \in Entries : e.release = "new"}
EveryCallStartsAtOne == \A e \in Ours : {o.attempt : o \in Attempted(e)} = 1..Cardinality(Attempted(e))
GivenUp(e) == (e.step = 1 /\ \E o \in Entries : o.step = 2 /\ o.seq = e.seq)
              \/ (phase = "Failed" /\ SameCall(e, Last(journal)))
EveryCallHasAllItsAttempts == \A e \in Ours : GivenUp(e) => Cardinality(Attempted(e)) = Attempts
\* What admission reserved: two action steps in a loop, each with all its attempts.
WithinThePlan == tickets <= 2 * Passes /\ cost <= 2 * Passes * Attempts
\* A server that dies changes no key and no count.
CrashChangesNothing == [][crashed' # crashed => UNCHANGED <<phase, journal, tickets, cost>>]_vars
====
