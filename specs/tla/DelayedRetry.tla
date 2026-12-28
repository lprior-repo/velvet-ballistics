---- MODULE DelayedRetry ----
EXTENDS Naturals, Sequences, TLC

\* One action that may be tried three times, 100 ms apart. A failure writes its
\* row together with the timer; when the timer is due, one batch resolves it and
\* issues the next ticket. The journal can refuse either batch, the server can
\* die, and a worker can still report on a ticket that was replaced.
MaxAttempts == 3

VARIABLES phase, attempt, due, rows, log, reply
vars == <<phase, attempt, due, rows, log, reply>>

\* T timers, W resolutions, A tickets, F run failures, S run successes.
Init == /\ phase = "Acting" /\ attempt = 1 /\ due = FALSE
        /\ rows = [T |-> 0, W |-> 0, A |-> 1, F |-> 0, S |-> 0]
        /\ log = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Times(op) == Len(SelectSeq(log, LAMBDA other : other = op))
Step(op) == /\ log' = Append(log, op)
            /\ PrintT("VBROW:" \o Text(log') \o "|" \o reply' \o "|" \o phase'
                      \o (IF phase' = "Acting" THEN ToString(attempt') ELSE "") \o "|"
                      \o ToString(rows'.T) \o ToString(rows'.W) \o ToString(rows'.A)
                      \o ToString(rows'.F) \o ToString(rows'.S))
\* A refusal and a crash can meet in one history; a late report comes alone.
Refusals == Times("refuse-fail") + Times("refuse-tick")
Calm == Times("late") = 0

Fail == /\ phase = "Acting" /\ reply' = "Ok" /\ UNCHANGED <<attempt, due>>
        /\ IF attempt < MaxAttempts
           THEN phase' = "Waiting" /\ rows' = [rows EXCEPT !.T = @ + 1]
           ELSE phase' = "Failed" /\ rows' = [rows EXCEPT !.F = @ + 1]
        /\ Step("fail")
Complete == /\ phase = "Acting" /\ reply' = "Ok" /\ phase' = "Finished"
            /\ rows' = [rows EXCEPT !.S = @ + 1] /\ UNCHANGED <<attempt, due>> /\ Step("complete")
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
         /\ reply' = (IF phase \in {"Acting", "Waiting"} THEN "Recovered" ELSE "Over")
         /\ UNCHANGED <<phase, attempt, rows>> /\ Step("crash")
Late == /\ Calm /\ Refusals + Times("crash") = 0 /\ rows.A + rows.T > 1 /\ phase \in {"Acting", "Waiting"}
        /\ reply' = "Late" /\ UNCHANGED <<phase, attempt, due, rows>> /\ Step("late")

Next == \/ Fail \/ (Times("expire") + Refusals + Times("crash") > 0 /\ Complete) \/ Expire \/ Tick \/ Crash \/ Late
        \/ Refuse("refuse-fail", phase = "Acting") \/ Refuse("refuse-tick", due)
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ phase \in {"Acting", "Waiting", "Failed", "Finished"} /\ attempt \in 1..MaxAttempts
          /\ due \in BOOLEAN /\ (due => phase = "Waiting")

\* Counted in the journal and in what happened outside, not in the phase.
OneTicketPerResolution == rows.A = rows.W + 1 /\ rows.A <= MaxAttempts
EveryDelayRunsOut == rows.W <= rows.T /\ rows.T <= rows.W + 1 /\ rows.W <= Times("expire")
\* Every expiry that no ticket has answered yet still makes the timer due.
ExpiredStaysDue == Times("expire") > rows.W => due
GivesUpOnlyAtTheLimit == rows.F > 0 => Times("fail") = MaxAttempts
EndsOnce == rows.F + rows.S <= 1
RefusedChangesNothing == [][reply' \in {"Refused", "Late"} => UNCHANGED <<phase, attempt, rows, due>>]_vars
DueRetryRuns == due ~> ~due
====
