---- MODULE HandlerSchedule ----
EXTENDS Naturals, Sequences, TLC

\* An action failed and its handler step is an action, a wait or a question. This
\* model is about the rows that hand the run over to the outside: the start of the
\* handler, the deadline of a timer and the schedule. A server of today writes them
\* in one batch. A journal of an older one can end between the start and the
\* schedule (cut = TRUE); then only the schedule is still owed. The journal can
\* refuse a batch, the run can be out of journal bytes, and the server can die.
\* `safe` holds the rows that a sync has covered: the journal is a strict one, so every
\* answer comes behind the sync of its rows, and a crash takes all the others.
Kinds == {"Action", "Wait", "Ask", "OpenAsk"}

VARIABLES kind, cut, up, held, rows, safe, ended, log, reply
vars == <<kind, cut, up, held, rows, safe, ended, log, reply>>

Init == /\ kind \in Kinds /\ cut \in BOOLEAN /\ up = FALSE /\ held = FALSE /\ ended = "No"
        /\ rows = [started |-> IF cut THEN 1 ELSE 0, deadline |-> 0, scheduled |-> 0,
                   settled |-> 0, finished |-> 0, failed |-> 0]
        /\ safe = rows /\ log = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Times(op) == Len(SelectSeq(log, LAMBDA other : other = op))
Faults == Times("refuse") + Times("over")
Where == CASE ended' # "No" -> ended' [] ~up' -> "Down" [] held' -> "Held" [] rows'.settled = 1 -> "Done" [] OTHER -> "Open"
Step(op) == /\ safe' = rows' /\ log' = Append(log, op) /\ UNCHANGED <<kind, cut>>
            /\ PrintT("VBROW:" \o kind \o (IF cut THEN "+" ELSE "-") \o ":" \o Text(log') \o "|"
                      \o reply' \o "|" \o Where \o "|" \o ToString(rows'.started)
                      \o ToString(rows'.deadline) \o ToString(rows'.scheduled) \o ToString(rows'.settled)
                      \o ToString(rows'.finished) \o ToString(rows'.failed))

Timed == kind \in {"Wait", "Ask"}
\* What one batch still has to add for the run to stand at its handler.
Handed == [rows EXCEPT !.started = 1, !.deadline = IF Timed THEN 1 ELSE 0, !.scheduled = 1]
Owed == ended = "No" /\ rows.scheduled = 0

\* A recovery drives the run in the same tick, an idle tick does it after a refusal.
Drive == /\ Owed /\ up' = TRUE /\ held' = TRUE /\ rows' = Handed /\ ended' = ended /\ reply' = "Ok"
         /\ Step("drive")
Refuse == /\ Owed /\ Faults < 2 /\ Times("over") = 0 /\ up' = TRUE /\ reply' = "Refused"
          /\ UNCHANGED <<held, rows, ended>> /\ Step("refuse")
\* The run ends instead. The start of the handler is part of the refused rows.
Over == /\ Owed /\ up /\ up' = TRUE /\ held' = FALSE /\ ended' = "Failed" /\ reply' = "Ok"
        /\ rows' = [rows EXCEPT !.failed = 1] /\ Step("over")
Reopen == /\ ended = "No" /\ rows.scheduled = 1 /\ rows.settled = 0 /\ ~up /\ up' = TRUE /\ held' = TRUE /\ reply' = "Ok"
          /\ UNCHANGED <<rows, ended>> /\ Step("reopen")
\* Somebody resumes a run that is not stopped. A pending action writes a row for it, a
\* timer or a question does not, and nothing else happens.
Poke == /\ up /\ held /\ Times("poke") = 0 /\ reply' = "Ok"
        /\ UNCHANGED <<up, held, rows, ended>> /\ Step("poke")
Crash == /\ up /\ ended = "No" /\ Times("crash") < 2 /\ up' = FALSE /\ held' = FALSE /\ reply' = "-"
         /\ rows' = safe /\ UNCHANGED ended /\ Step("crash")
\* The action completes, the timer is due or the question is answered.
Settle == /\ up /\ held /\ held' = FALSE /\ ended' = "Finished" /\ reply' = "Ok" /\ UNCHANGED up
          /\ rows' = [rows EXCEPT !.settled = 1, !.finished = 1] /\ Step("settle")
\* The outcome is written, and the batch behind it that ends the run is refused. Each
\* resume leaves a row, and a resume or a restart goes on behind the handler.
Half == /\ up /\ held /\ Faults + Times("poke") + Times("crash") = 0 /\ held' = FALSE /\ reply' = "Half"
        /\ rows' = [rows EXCEPT !.settled = 1] /\ UNCHANGED <<up, ended>> /\ Step("half")
Again == /\ up /\ ended = "No" /\ rows.settled = 1 /\ Times("again") < 2 /\ reply' = "Refused"
         /\ UNCHANGED <<up, held, rows, ended>> /\ Step("again")
Finish == /\ ended = "No" /\ rows.settled = 1 /\ up' = TRUE /\ ended' = "Finished" /\ reply' = "Ok"
          /\ rows' = [rows EXCEPT !.finished = 1] /\ UNCHANGED held /\ Step("finish")

Next == Drive \/ Refuse \/ Over \/ Reopen \/ Poke \/ Crash \/ Settle \/ Half \/ Again \/ Finish
Spec == Init /\ [][Next]_vars /\ WF_vars(Drive \/ Reopen) /\ WF_vars(Settle) /\ WF_vars(Finish)

TypeOK == /\ kind \in Kinds /\ cut \in BOOLEAN /\ up \in BOOLEAN /\ held \in BOOLEAN
          /\ ended \in {"No", "Finished", "Failed"}
          /\ rows \in [{"started", "deadline", "scheduled", "settled", "finished", "failed"} -> 0..2]
\* Nothing that anybody was told of can be lost.
AnsweredIsSynced == safe = rows
\* A ticket, a timer or an open question exists only over its own row, and while
\* the server is up the row has one.
HeldByItsRow == up => (held <=> rows.scheduled = rows.settled + 1)
\* However often a batch was refused or the server died: one start, one schedule.
HandedOverOnce == rows.started <= 1 /\ rows.scheduled <= 1 /\ rows.deadline <= rows.scheduled
\* No schedule without its start, and none for a run that ended without it.
ScheduleIsLed == /\ rows.scheduled > 0 => rows.started = 1
                 /\ rows.failed > 0 => rows.scheduled = 0
\* Refusals, resumes and restarts never fail a run. Only a journal without room does.
FailsOnlyOutOfRoom == rows.failed > 0 => Times("over") > 0
\* The run ends once, whatever happened to its batches.
Ends == <>(rows.finished + rows.failed = 1)
====
