---- MODULE RecoveryCuts ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* A run goes through a plan: plain steps, a step that waits for the outside (`mid`),
\* plain steps, and in a loop all of it twice. Every batch is atomic. The server can die
\* behind any of them, also between the result of `mid` and the steps behind it, behind
\* a resume, with a gate open and behind its decision. The next server has the rows and
\* nothing else: `Rebuild` reads the whole run off them, `run` is what the live engine
\* counted as it went.
CONSTANT Crashes

\* A case is <<shape, kind, handled, pace>>. The plain steps in front of the first
\* `mid`, between two of them, and behind the last one:
\* The handler of a group stands behind the group. A failure gives up the rest of the
\* group, six steps. `chain` is such a group with one more action behind it, `pair` two steps
\* that wait. Only the first of the two can have a handler. `after` is a wait behind one that
\* breaks at once, whose handler and a plain step stand in between.
Leaves(c) == c[1] \in {"lanes", "chain"}
GivenUp(c, routed) == IF Leaves(c) THEN 6 * routed ELSE 0
\* A handler stands right behind its step, and a question has a step that takes the answer.
Lead(c) == CASE c[1] \in {"line", "pair"} -> 2 [] c[1] \in {"lanes", "chain"} -> 4
             [] c[1] = "after" -> 5 [] OTHER -> 3
More(c) == (IF c[3] /\ ~Leaves(c) THEN 1 ELSE 0) + (IF c[2] \in {"Ask", "Late"} THEN 1 ELSE 0)
Turn(c) == (CASE c[1] = "loop" -> 3 [] c[1] = "pair" -> 1 [] c[1] = "chain" -> 7 [] OTHER -> 2) + More(c)
Rest(c) == CASE c[1] = "pair" -> IF c[2] \in {"Ask", "Late"} THEN 2 ELSE 1
             [] c[1] \in {"line", "chain", "after"} -> 1 + More(c)
             [] c[1] = "loop" -> 4 + More(c)
             [] c[1] = "lanes" -> 7 + More(c)
             [] OTHER -> 3 + More(c)
\* A step that breaks by itself waits for nothing: it costs its unit and the handler is next.
Breaks(c) == c[2] = "Break"
Passes(c) == IF Breaks(c) THEN 0 ELSE IF c[1] \in {"loop", "pages", "chain", "pair"} THEN 2 ELSE 1
Whole(c) == CASE c[1] = "loop" -> 14 [] c[1] = "pages" -> 12 [] c[1] = "lanes" -> 6 [] OTHER -> 5
\* `Later3` has a try between the first and the last one.
Tries(c) == CASE c[2] = "Later3" -> 3 [] c[2] \in {"Now", "Later"} -> 2 [] OTHER -> 1
Acts(c) == c[2] \in {"Act", "Now", "Later", "Later3"}

Cases == {
    <<"line", "Act", TRUE, "step">>, <<"line", "Now", TRUE, "all">>, <<"line", "Later", TRUE, "all">>,
    <<"line", "Ask", FALSE, "step">>, <<"line", "Wait", FALSE, "step">>,
    <<"loop", "Act", TRUE, "all">>, <<"loop", "Now", TRUE, "all">>, <<"loop", "Later", FALSE, "all">>,
    <<"loop", "Ask", FALSE, "all">>, <<"loop", "Wait", FALSE, "step">>,
    <<"pages", "Act", FALSE, "step">>, <<"pages", "Now", TRUE, "all">>, <<"pages", "Later", TRUE, "all">>,
    <<"pages", "Ask", FALSE, "all">>, <<"pages", "Wait", FALSE, "all">>,
    <<"lanes", "Act", TRUE, "step">>, <<"lanes", "Now", TRUE, "all">>, <<"lanes", "Later", TRUE, "all">>,
    <<"lanes", "Ask", FALSE, "step">>, <<"lanes", "Wait", FALSE, "all">>, <<"lanes", "Later", FALSE, "all">>,
    <<"line", "Late", FALSE, "step">>, <<"pages", "Late", FALSE, "all">>,
    <<"line", "Break", TRUE, "step">>, <<"loop", "Break", TRUE, "step">>, <<"pages", "Break", TRUE, "all">>,
    <<"lanes", "Break", TRUE, "step">>, <<"line", "Open", FALSE, "step">>, <<"pages", "Open", FALSE, "all">>,
    <<"chain", "Later", TRUE, "all">>,
    <<"pair", "Wait", FALSE, "all">>, <<"pair", "Ask", FALSE, "all">>, <<"pair", "Act", TRUE, "all">>,
    <<"pair", "Now", TRUE, "all">>, <<"pair", "Later", TRUE, "all">>, <<"pair", "Late", FALSE, "all">>,
    <<"after", "Wait", FALSE, "step">>, <<"pages", "Later3", TRUE, "all">>}
\* In these the next server works, too, before it dies.
Twice == {<<"line", "Act", TRUE, "step">>, <<"loop", "Now", TRUE, "all">>, <<"pages", "Later3", TRUE, "all">>,
          <<"lanes", "Later", TRUE, "all">>, <<"pair", "Ask", FALSE, "all">>}

VARIABLES case, journal, run, up, stuck, log, reply
vars == <<case, journal, run, up, stuck, log, reply>>

\* units: plain steps done, settled: passes of `mid`, routed: failures sent to the
\* handler, charge: what the plan's budget was charged, try: the last try of the action,
Fresh == [units |-> 0, settled |-> 0, routed |-> 0, charge |-> 0, hold |-> "None", try |-> 0,
          fence |-> 0, out |-> 0, lanes |-> 0, gate |-> FALSE, attempt |-> 1, end |-> "No"]
Aside == [Fresh EXCEPT !.end = "Aside"]
Row(k, try, fence) == [k |-> k, try |-> try, fence |-> fence]
Plain == Row("U", 0, 0)
Units(n) == [i \in 1..n |-> Plain]

Goal(c, settled, routed) ==
    IF Breaks(c) THEN Whole(c)
    ELSE IF settled = 0 THEN Lead(c)
    ELSE Lead(c) + (settled - 1) * Turn(c) + (IF settled < Passes(c) THEN Turn(c) ELSE Rest(c))
         - GivenUp(c, routed)

(* The live engine *)
\* The lanes of a group open with its first step and close with the join, its last one.
Join(c) == Lead(c) + 6 + More(c)
LanesAfter(c, s, units) ==
    IF ~Leaves(c) \/ units < 3 THEN 0
    ELSE IF Breaks(c) THEN IF units > Lead(c) THEN 0 ELSE 2
    ELSE IF s.routed > 0 \/ units >= Join(c) THEN 0 ELSE 2
Walk(c, s, n) == [s EXCEPT !.units = @ + n, !.charge = @ + n, !.lanes = LanesAfter(c, s, s.units + n)]
\* A redrive is a new call of the failed step. It always starts at action attempt 1;
\* the checkpoint restores the retry policy capacity separately.
Again(s) == 1
Hold(c, s) ==
    IF Acts(c) THEN [s EXCEPT !.hold = "Ticket", !.try = Again(s), !.fence = @ + 1]
    ELSE [s EXCEPT !.hold = c[2], !.charge = @ + 1]
HoldRows(c, s) == IF Acts(c) THEN <<Row("T", Again(s), s.fence + 1)>>
                  ELSE <<Row(CASE c[2] = "Wait" -> "W" [] c[2] = "Open" -> "B" [] OTHER -> "Q", 0, 0)>>
Left(c, s) == Goal(c, s.settled, s.routed) - s.units
\* What the next drive does: one step, or everything up to the next wait or the end.
Pace(c, s) == IF c[4] = "step" /\ Left(c, s) > 0 THEN 1 ELSE Left(c, s)
Reaches(c, s) == c[4] = "all" \/ Left(c, s) = 0
Driven(c, s) ==
    LET walked == Walk(c, s, Pace(c, s)) IN
    IF ~Reaches(c, s) THEN walked
    ELSE IF s.settled < Passes(c) THEN Hold(c, walked)
    ELSE [walked EXCEPT !.end = "Finished"]
DrivenRows(c, s) ==
    Units(Pace(c, s)) \o (IF ~Reaches(c, s) THEN <<>>
                          ELSE IF s.settled < Passes(c) THEN HoldRows(c, s) ELSE <<Row("F", 0, 0)>>)
Free(s) == s.hold = "None" /\ ~s.gate /\ s.end = "No"

(* The next server *)
SignificantOf(j) == SelectSeq(j, LAMBDA r : r.k \notin {"R", "G", "H"})
CountOf(j, k) == Len(SelectSeq(j, LAMBDA r : r.k = k))
Of(k) == CountOf(journal, k)
\* A failure goes to the handler unless its own batch holds the next try, the timer for it
\* or the end of the run.
Final(s, i) ==
    s[i].k = "X" /\ (i = Len(s) \/ s[i + 1].k \notin {"T", "D", "N"})
FinalsOf(j) == Cardinality({i \in DOMAIN SignificantOf(j) : Final(SignificantOf(j), i)})
Finals == FinalsOf(journal)
LastTicketOf(j) == LET t == SelectSeq(j, LAMBDA r : r.k = "T") IN
              IF t = <<>> THEN Row("T", 0, 0) ELSE t[Len(t)]
LastTicket == LastTicketOf(journal)
LastResultOf(j) == LET o == SelectSeq(j, LAMBDA r : r.k \in {"O", "A"}) IN
              IF o = <<>> THEN 0 ELSE o[Len(o)].fence
\* This release writes a failure together with what follows it. In the journals of older ones it
\* can be the last row. If a retry without a delay is still possible then, they may owe that
\* retry or the handler, and nobody can tell which.
Undecided(c, j) == LET s == SignificantOf(j) IN
    s # <<>> /\ s[Len(s)].k = "X" /\ c[2] = "Now" /\ s[Len(s)].try < Tries(c)
RebuildOf(c, j) ==
    LET s == SignificantOf(j)
        n(k) == CountOf(j, k)
        last == IF s = <<>> THEN "-" ELSE s[Len(s)].k
        settled == n("O") + n("A") + n("V") - n("D") + (IF last = "D" THEN 1 ELSE 0) + FinalsOf(j)
        hold == CASE last = "T" -> "Ticket" [] last = "D" -> "Timer" [] last = "W" -> "Wait"
                  [] last \in {"Q", "B"} -> c[2] [] OTHER -> "None"
        gates == SelectSeq(j, LAMBDA r : r.k \in {"G", "H"})
    IN IF Undecided(c, j) THEN Aside
       ELSE [units |-> n("U"), settled |-> settled, routed |-> FinalsOf(j),
             charge |-> n("U") + settled - FinalsOf(j) + (IF hold \in {"Wait", "Ask", "Late", "Open"} THEN 1 ELSE 0),
             hold |-> hold, try |-> LastTicketOf(j).try,
             fence |-> LastTicketOf(j).fence, out |-> LastResultOf(j),
             lanes |-> IF Leaves(c) /\ n("U") \in 3..(IF Breaks(c) THEN Lead(c) ELSE Join(c) - 1) /\ FinalsOf(j) = 0 THEN 2 ELSE 0,
             gate |-> gates # <<>> /\ gates[Len(gates)].k = "G", attempt |-> 1 + n("N"),
             end |-> CASE last = "F" -> "Finished" [] last = "N" -> "Failed" [] OTHER -> "No"]

Rebuild(c) == RebuildOf(c, journal)

(* One operation of the outside, its rows and the drive behind it *)
\* A server dies, or an older one died in the middle of what is one batch today.
Deaths == {"crash", "older"}
Times(ops) == Len(SelectSeq(log, LAMBDA o : o \in ops))
RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Name(c) == c[1] \o "-" \o c[2] \o (IF c[3] THEN "-handled" ELSE "") \o "-" \o c[4]
Phase(s) == CASE s.end # "No" -> s.end [] s.gate -> "Gate"
              [] s.hold \in {"Ticket", "Timer"} -> s.hold \o ToString(s.try) [] OTHER -> s.hold
\* Behind a crash the replay lets both servers go on to the end by itself.
MayFail == Times(Deaths) = 0 \/ (case \in Twice /\ Times(Deaths) < Crashes)
Worked == Len(log) - (CHOOSE i \in DOMAIN log : log[i] \in Deaths)
Show(s) == IF s.end # "No" THEN "" ELSE
           "|" \o ToString(s.charge) \o "|" \o ToString(s.fence) \o "|" \o ToString(s.out) \o "|" \o ToString(s.lanes) \o "|" \o ToString(s.attempt)
           \o "|" \o ToString(Of("R")')
Say(op) == /\ log' = Append(log, op) /\ UNCHANGED case
           /\ (Times(Deaths) = 0 \/ op \in Deaths) =>
              PrintT("VBROW:" \o Name(case) \o ":" \o Text(log') \o "|" \o reply' \o "|" \o Phase(run') \o Show(run'))
Commit(op, rows, s) ==
    /\ reply' = "Ok" /\ UNCHANGED up /\ stuck' = FALSE
    /\ IF Free(s) THEN journal' = journal \o rows \o DrivenRows(case, s) /\ run' = Driven(case, s)
       ELSE journal' = journal \o rows /\ run' = s
    /\ Say(op)
\* The rows of the result are written and the batch behind them is refused.
Half(op, rows, s) == /\ Free(s) /\ Times(Deaths \cup {"gate", "poke"}) = 0
                     /\ Times({"done/", "answer/", "expire/"}) = 0
                     /\ reply' = "Half" /\ UNCHANGED up /\ stuck' = TRUE
                     /\ journal' = journal \o rows /\ run' = s /\ Say(op \o "/")
Either(op, rows, s) == Commit(op, rows, s) \/ Half(op, rows, s)

Released(s) == [s EXCEPT !.hold = "None"]
\* The value names the operation that made it.
Value == Len(log) + 1
Done == /\ up /\ run.hold = "Ticket"
        /\ Either("done", <<Row("O", run.try, Value)>>,
                  [Released(run) EXCEPT !.settled = @ + 1, !.charge = @ + 1, !.out = Value])
Answer == /\ up /\ run.hold = "Ask"
          /\ Either("answer", <<Row("A", 0, Value)>>, [Released(run) EXCEPT !.settled = @ + 1, !.out = Value])
Handled == case[3] /\ (case[1] \in {"chain", "pair"} => run.settled = 0)
Routed == LET s == [Released(run) EXCEPT !.settled = @ + 1, !.routed = @ + 1]
          IN [s EXCEPT !.lanes = IF Leaves(case) THEN 0 ELSE @]
\* A run that fails keeps its place, and an operator may start it once more from there. The
\* question that it repeats is taken back.
Failed(s) == [Released(s) EXCEPT !.end = "Failed"]
\* The last try fails, or a failure that no retry can help.
\* The failure and the start of the handler are one batch.
Settles(op) == IF Handled THEN Commit(op, <<Row("X", run.try, 0)>>, Routed)
               ELSE Commit(op, <<Row("X", run.try, 0), Row("N", 0, 0)>>, Failed(run))
Fail == /\ up /\ run.hold = "Ticket" /\ MayFail
        /\ IF run.try = Tries(case) THEN Settles("fail")
           ELSE IF case[2] = "Now"
           THEN Commit("fail", <<Row("X", run.try, 0), Row("T", run.try + 1, run.fence + 1)>>,
                       [run EXCEPT !.try = @ + 1, !.fence = @ + 1])
           ELSE Commit("fail", <<Row("X", run.try, 0), Row("D", run.try, 0)>>, [run EXCEPT !.hold = "Timer"])
GiveUp == /\ up /\ run.hold = "Ticket" /\ run.try < Tries(case) /\ Handled /\ MayFail /\ Times({"give-up"}) = 0
          /\ Settles("give-up")
\* The journal refuses that batch. Nothing has happened, and the failure can be told again.
Refused == /\ up /\ run.hold = "Ticket" /\ Handled /\ case[1] = "line" /\ Times(Deaths \cup {"give-up", "give-up!", "poke"}) = 0
           /\ reply' = "Kept" /\ UNCHANGED <<journal, run, up, stuck>> /\ Say("give-up!")
Expire == /\ up
          /\ \/ /\ run.hold = "Wait"
                /\ Either("expire", <<Row("V", 0, 0)>>, [Released(run) EXCEPT !.settled = @ + 1])
             \/ /\ run.hold = "Timer"
                /\ Commit("expire", <<Row("V", 0, 0), Row("T", run.try + 1, run.fence + 1)>>,
                          [run EXCEPT !.hold = "Ticket", !.try = @ + 1, !.fence = @ + 1])
             \/ /\ run.hold = "Late"
                /\ Commit("expire", <<Row("N", 0, 0)>>, [Failed(run) EXCEPT !.charge = @ - 1])
\* The operator redrives a failed run on a new server. The failed step is reopened
\* with action attempt 1; finished steps remain settled in the checkpoint.
Retry == /\ up /\ run.end = "Failed" /\ run.attempt = 1 /\ Times(Deaths) = 0
         /\ Commit("retry", <<>>, [run EXCEPT !.end = "No", !.attempt = 2])
Go == /\ up /\ Free(run) /\ ~stuck /\ Commit("go", <<>>, run)
Resume == /\ up /\ stuck /\ Free(run) /\ Commit("resume", <<Row("R", 0, 0)>>, run)
\* The row of the resume is written and the batch behind it is refused again.
AgainRefused == /\ up /\ case[1] = "line" /\ stuck /\ Free(run) /\ Times(Deaths \cup {"resume/"}) = 0
                /\ reply' = "Half" /\ journal' = Append(journal, Row("R", 0, 0)) /\ UNCHANGED <<up, stuck, run>>
                /\ Say("resume/")
\* A resume of a run that waits for its action leaves a row and changes nothing.
Poke == /\ up /\ run.hold = "Ticket" /\ run.settled = 0 /\ Times(Deaths \cup {"poke"}) = 0 /\ Commit("poke", <<Row("R", 0, 0)>>, run)
OpenGate == /\ up /\ run.units > 0 /\ Free(run) /\ ~stuck /\ case[4] = "step" /\ Times(Deaths \cup {"gate", "poke"}) = 0
            /\ Commit("gate", <<Row("G", 0, 0)>>, [run EXCEPT !.gate = TRUE])
Approve == /\ up /\ run.gate
           /\ Commit("approve", <<Row("H", 0, 0), Row("R", 0, 0)>>, [run EXCEPT !.gate = FALSE])
\* The next server goes on from these rows.
TakeOver(op, rows) ==
    LET s == RebuildOf(case, rows) IN
    /\ reply' = (IF s.end = "Aside" THEN "Refused" ELSE "Recovered") /\ stuck' = FALSE
    /\ up' = (s.end = "No")
    /\ IF Free(s) THEN journal' = rows \o DrivenRows(case, s) /\ run' = Driven(case, s)
       ELSE journal' = rows /\ run' = s
    /\ Say(op)
Crash == /\ up /\ run.end = "No" /\ Times(Deaths) < Crashes
         \* A second crash matters only if the server before it wrote something: by itself, or
         \* in one or two operations.
         /\ (Times(Deaths) = 1 => IF log[Len(log)] \in Deaths THEN Free(run) ELSE case \in Twice /\ Worked <= 2)
         /\ TakeOver("crash", journal)
\* An older release wrote the failure first and what follows it later. It died in between.
LastFailure == CHOOSE i \in DOMAIN journal : journal[i].k = "X" /\ \A m \in (i + 1)..Len(journal) : journal[m].k # "X"
Older == /\ up /\ Times(Deaths) = 0 /\ log # <<>> /\ log[Len(log)] \in {"fail", "give-up"} /\ run.end # "Failed"
         /\ journal[LastFailure + 1].k \notin {"T", "D"}
         /\ TakeOver("older", SubSeq(journal, 1, LastFailure))

\* A damaged disk, not a crash: a row in the middle is gone, or a row of the admission stands
\* behind the steps. That run is refused as a whole.
Damage(op) == /\ up /\ run.hold # "None" /\ log # <<>> /\ \A i \in DOMAIN log : log[i] = "go"
              /\ reply' = "Refused" /\ up' = FALSE /\ run' = Aside /\ UNCHANGED <<journal, stuck>> /\ Say(op)

Init == /\ case \in Cases /\ up = TRUE /\ stuck = FALSE /\ log = <<>> /\ reply = "-"
        /\ journal = <<>> /\ run = Fresh
Default == Done \/ Answer \/ Expire \/ Go \/ Resume \/ Approve
Next == Default \/ AgainRefused \/ Retry \/ Fail \/ GiveUp \/ Refused \/ Older \/ Poke \/ OpenGate \/ Crash \/ Damage("lose") \/ Damage("late")
Spec == Init /\ [][Next]_vars /\ WF_vars(Default)

TypeOK == /\ run.hold \in {"None", "Ticket", "Timer", "Wait", "Ask", "Late", "Open"} /\ run.lanes \in {0, 2}
          /\ run.end \in {"No", "Finished", "Failed", "Aside"} /\ up \in BOOLEAN /\ stuck \in BOOLEAN
\* What a server that starts now would hold is what this one holds.
RecoveredIsLive == run.end \in {"No", "Finished"} => Rebuild(case) = run
\* The plain steps of a plan when nothing leaves it early, counted in the compiled plans. Each
\* question adds the step that takes its answer, and the run goes through a handler that
\* stands behind its step also when nothing failed.
InThePlan(c) ==
    LET waits == CASE c[1] \in {"loop", "pages", "chain", "pair"} -> 2 [] OTHER -> 1
        steps == CASE c[1] = "line" -> 3 [] c[1] = "loop" -> 10 [] c[1] = "pages" -> 8 [] c[1] = "lanes" -> 11
                   [] c[1] = "chain" -> 12 [] c[1] = "pair" -> 4 [] c[1] = "after" -> 6
    IN steps + (IF c[2] \in {"Ask", "Late"} THEN waits ELSE 0)
             + (IF ~c[3] \/ c[1] \in {"lanes", "chain"} THEN 0 ELSE IF c[1] = "pair" THEN 1 ELSE waits)
\* A failure behind which the run leaves its group leaves the six steps out that were still open.
LeftOut(c) == IF c[1] \in {"lanes", "chain"} /\ Finals > 0 THEN 6 ELSE 0
\* The same count for the plans whose step breaks by itself.
Broken(c) == CASE c[1] = "line" -> 5 [] c[1] = "loop" -> 14 [] c[1] = "pages" -> 12 [] c[1] = "lanes" -> 6
\* Nothing is done twice and nothing left out, however often the server died.
EveryStepOnce == run.end = "Finished" =>
    /\ Of("U") = (IF case[2] = "Break" THEN Broken(case) ELSE InThePlan(case) - LeftOut(case))
    /\ Of("O") + Of("A") + Of("V") - Of("D") + Finals = Passes(case)
    /\ Of("F") = 1
\* A try is dispatched once, and always with a larger fence than every one before it.
Tickets == SelectSeq(journal, LAMBDA r : r.k = "T")
OneTicketPerTry == Of("T") <= Of("O") + Of("X") + 1 /\ Of("O") + Of("X") <= Of("T")
FencesGrow == \A i \in DOMAIN Tickets : Tickets[i].fence = i
\* No plain step and no dispatch between the opening of a gate and its decision.
GateHolds == \A i, j \in DOMAIN journal :
    i < j /\ journal[i].k = "G" /\ journal[j].k \in {"U", "T", "F"} => \E m \in i..j : journal[m].k = "H"
\* No journal of this release is set aside, wherever the server died, and no failure stands alone
\* at its end. Of the older journals one kind is, and nothing is written to it: the one that ends
\* with a failure whose retry may still be owed.
FailureIsFollowed == run.end # "Aside" /\ journal # <<>> =>
    LET moving == SelectSeq(journal, LAMBDA r : r.k \notin {"R", "G", "H"}) IN moving = <<>> \/ moving[Len(moving)].k # "X"
SetAside == run.end = "Aside" => log[Len(log)] \in {"lose", "late"} \/
    LET moving == SelectSeq(journal, LAMBDA r : r.k # "R") IN
    /\ log[Len(log)] = "older" /\ case[2] = "Now" /\ moving[Len(moving)].try < Tries(case)
\* Only a wait of an old plan that no event and no timer ends goes on.
Ends == <>(run.end # "No" \/ run.hold = "Open")

\* The attempt of a checkpoint is for the NEXT run. Only a step start makes
\* that run durable in this immediate-retry slice (see RedriveCuts).
LastSchedule(rows) ==
    LET indices == {i \in DOMAIN rows : rows[i][1] = "S"}
    IN IF indices = {} THEN <<1,0,0>>
       ELSE rows[CHOOSE i \in indices : \A j \in indices : j <= i][2]
CutState(rows) ==
    LET ticket == LastSchedule(rows)
        last == rows[Len(rows)][1]
        epoch == IF \E i \in DOMAIN rows : rows[i] = <<"B",2>> THEN 2 ELSE 1
    IN [ticket |-> ticket, pending |-> last = "S", epoch |-> epoch,
        approval |-> IF epoch = 1 THEN 1 ELSE 0]
====
