---- MODULE DelayedRetry ----
EXTENDS Naturals, Sequences, TLC

\* One action that may be tried three times, 100 ms apart. A failure writes its
\* row together with the timer; when the timer is due, one batch resolves it and
\* issues the next ticket. The journal can refuse either batch, the server can
\* die, and a worker can still report on a ticket that was replaced. Without a delay
\* (wait = FALSE) one batch holds the failure and the next ticket, and no timer is set.
\* The result of the action is a batch, and the end of the run is another. When only
\* that one is refused ("refuse-end") the run has no ticket and no end until a resume.
\* `safe` holds the rows that a sync has covered: the journal is a strict one, so every
\* answer comes behind the sync of its rows, and a crash takes all the others.
MaxAttempts == 3

VARIABLES wait, phase, attempt, due, rows, safe, log, reply
vars == <<wait, phase, attempt, due, rows, safe, log, reply>>

\* X failures and O results of the action, T timers, W resolutions, A tickets, F run
\* failures, S run successes.
Init == /\ wait \in BOOLEAN /\ phase = "Acting" /\ attempt = 1 /\ due = FALSE
        /\ rows = [X |-> 0, O |-> 0, T |-> 0, W |-> 0, A |-> 1, F |-> 0, S |-> 0]
        /\ safe = rows /\ log = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Times(op) == Len(SelectSeq(log, LAMBDA other : other = op))
Step(op) == /\ safe' = rows' /\ log' = Append(log, op) /\ UNCHANGED wait
            /\ PrintT("VBROW:" \o (IF wait THEN "wait:" ELSE "now:") \o Text(log') \o "|" \o reply' \o "|" \o phase'
                      \o (IF phase' = "Acting" THEN ToString(attempt') ELSE "") \o "|"
                      \o ToString(rows'.X) \o ToString(rows'.O) \o ToString(rows'.T) \o ToString(rows'.W)
                      \o ToString(rows'.A) \o ToString(rows'.F) \o ToString(rows'.S))
\* Somebody resumes the run while its action is out, or while its end is still refused.
\* The journal gets a row for that, and nothing else happens.
\* A refusal and a crash can meet in one history; a late report comes alone.
Refusals == Times("refuse-fail") + Times("refuse-tick") + Times("refuse-end")
Pokes == Times("poke") + Times("refuse-resume")
Calm == Times("late") = 0

Fail == /\ phase = "Acting" /\ reply' = "Ok" /\ UNCHANGED due
        /\ CASE attempt = MaxAttempts -> /\ phase' = "Failed" /\ UNCHANGED attempt
                                         /\ rows' = [rows EXCEPT !.X = @ + 1, !.F = @ + 1]
             [] attempt < MaxAttempts /\ wait -> /\ phase' = "Waiting" /\ UNCHANGED attempt
                                                 /\ rows' = [rows EXCEPT !.X = @ + 1, !.T = @ + 1]
             [] OTHER -> /\ UNCHANGED phase /\ attempt' = attempt + 1
                         /\ rows' = [rows EXCEPT !.X = @ + 1, !.A = @ + 1]
        /\ Step("fail")
Complete == /\ phase = "Acting" /\ reply' = "Ok" /\ phase' = "Finished"
            /\ rows' = [rows EXCEPT !.O = @ + 1, !.S = @ + 1] /\ UNCHANGED <<attempt, due>> /\ Step("complete")
HalfComplete == /\ phase = "Acting" /\ Calm /\ Refusals = 0 /\ reply' = "Half" /\ phase' = "Done"
                /\ rows' = [rows EXCEPT !.O = @ + 1] /\ UNCHANGED <<attempt, due>> /\ Step("refuse-end")
Poke(op, enabled) == /\ enabled /\ Calm /\ Pokes = 0 /\ reply' = (IF op = "poke" THEN "Ok" ELSE "Refused")
                     /\ UNCHANGED <<phase, attempt, due, rows>> /\ Step(op)
Resume == /\ phase = "Done" /\ reply' = "Ok" /\ phase' = "Finished"
          /\ rows' = [rows EXCEPT !.S = @ + 1] /\ UNCHANGED <<attempt, due>> /\ Step("resume")
Expire == /\ phase = "Waiting" /\ ~due /\ due' = TRUE /\ reply' = "-"
          /\ UNCHANGED <<phase, attempt, rows>> /\ Step("expire")
Tick == /\ phase = "Waiting" /\ (due \/ (Times("tick") = 0 /\ log[Len(log)] = "crash")) /\ reply' = "Ok"
        /\ IF due THEN /\ phase' = "Acting" /\ attempt' = attempt + 1 /\ due' = FALSE
                       /\ rows' = [rows EXCEPT !.W = @ + 1, !.A = @ + 1]
           ELSE UNCHANGED <<phase, attempt, due, rows>>
        /\ Step("tick")
Refuse(op, enabled) == /\ enabled /\ Calm /\ Refusals = 0 /\ reply' = "Refused"
                       /\ UNCHANGED <<phase, attempt, due, rows>> /\ Step(op)
\* The deadline survives, so a timer that was due is due again after the restart.
Crash == /\ Calm /\ Times("crash") = 0 /\ due' = due
         /\ reply' = (IF phase \in {"Failed", "Finished"} THEN "Over" ELSE "Recovered")
         /\ IF phase = "Done" THEN phase' = "Finished" /\ rows' = [safe EXCEPT !.S = @ + 1]
            ELSE UNCHANGED phase /\ rows' = safe
         /\ UNCHANGED attempt /\ Step("crash")
Late == /\ Calm /\ Times("crash") = 0
        /\ phase = "Done" \/ (Refusals = 0 /\ rows.A + rows.T > 1 /\ phase \in {"Acting", "Waiting"})
        /\ reply' = "Late" /\ UNCHANGED <<phase, attempt, due, rows>> /\ Step("late")

Next == \/ Fail \/ HalfComplete \/ Resume \/ Poke("poke", phase = "Acting" /\ rows.A > 1 /\ Refusals = 0) \/ Poke("refuse-resume", phase = "Done") \/ (Times(IF wait THEN "expire" ELSE "fail") + Refusals + Times("crash") > 0 /\ Complete) \/ Expire \/ Tick \/ Crash \/ Late
        \/ Refuse("refuse-fail", phase = "Acting") \/ Refuse("refuse-tick", due)
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ wait \in BOOLEAN /\ phase \in {"Acting", "Waiting", "Done", "Failed", "Finished"} /\ attempt \in 1..MaxAttempts
          /\ due \in BOOLEAN /\ (due => phase = "Waiting")

\* Nothing that anybody was told of can be lost.
AnsweredIsSynced == safe = rows
\* Counted in the journal and in what happened outside, not in the phase.
OneTicketPerResolution == rows.A <= MaxAttempts /\ rows.A = 1 + (IF wait THEN rows.W ELSE rows.X - rows.F)
FailuresAreWritten == rows.X = Times("fail")
EveryDelayRunsOut == rows.W <= rows.T /\ rows.T <= rows.W + 1 /\ rows.W <= Times("expire")
\* Every expiry that no ticket has answered yet still makes the timer due.
ExpiredStaysDue == Times("expire") > rows.W => due
GivesUpOnlyAtTheLimit == rows.F > 0 => Times("fail") = MaxAttempts
EndsOnce == rows.F + rows.S <= 1
\* The result of an action is written once, and a run ends well only behind it.
ResultIsWrittenOnce == rows.O <= 1 /\ rows.S <= rows.O /\ (rows.O = 1 => rows.F = 0)
RefusedChangesNothing == [][reply' \in {"Refused", "Late"} => UNCHANGED <<phase, attempt, rows, due>>]_vars
DueRetryRuns == due ~> ~due
====
