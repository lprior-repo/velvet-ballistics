---- MODULE WaitDeadline ----
EXTENDS Integers, Sequences, TLC

\* One timed wait or ask, or one delayed action retry, armed once, over any number
\* of restarts. True time passes whether the process is up or down. The wall clock may be set forward
\* or back while the process is down; the monotonic clock never moves back.
\* Times are relative, so the state space is finite without a bound on restarts:
\*   left   true time until the instant fixed when the timer was armed
\*   arm    monotonic time until the installed timer fires
\*   back   how far the wall clock is behind true time (negative: ahead)
\*   since  arm at the last restart, minus the time passed since (history)
\* Schedule and deadline rows are one atomic batch, so a restart sees both or none.
\* A journal written before deadlines were recorded has dated = FALSE; a retry always
\* had one. A live retry timer runs one unit longer than its delay, and a delay of
\* zero has no timer.

CONSTANTS Full, MaxStep
VARIABLES kind, dated, full, left, arm, back, stepped, up, fired, since
vars == <<kind, dated, full, left, arm, back, stepped, up, fired, since>>

Low == -(MaxStep + 1)
Min(a, b) == IF a < b THEN a ELSE b
Max(a, b) == IF a > b THEN a ELSE b

\* What the journal and the wall clock say is left: deadline row minus wall clock.
RowLeft == left + back
Armed == IF ~dated THEN full
         ELSE IF RowLeft < 0 THEN 0 ELSE Min(RowLeft + 1, full)

Length == IF kind = "Retry" THEN full + 1 ELSE full
Init == /\ kind \in {"Wait", "Ask", "Retry"} /\ dated \in BOOLEAN /\ full \in Full
        /\ (kind = "Retry" => dated /\ full > 0)
        /\ left = full /\ arm = Length /\ since = Length
        /\ back = 0 /\ stepped = FALSE /\ up = TRUE /\ fired = FALSE

Time == /\ ~fired /\ (left > Low \/ arm > 0) /\ (up => arm > 0)
        /\ left' = Max(left - 1, Low) /\ arm' = Max(arm - 1, 0)
        /\ since' = Max(since - 1, 0)
        /\ UNCHANGED <<kind, dated, full, back, stepped, up, fired>>
Crash == /\ up /\ ~fired /\ up' = FALSE
         /\ UNCHANGED <<kind, dated, full, left, arm, back, stepped, fired, since>>
StepClock == /\ ~up /\ ~stepped /\ stepped' = TRUE
             /\ back' \in (-MaxStep..MaxStep) \ {0}
             /\ UNCHANGED <<kind, dated, full, left, arm, up, fired, since>>
Restart == /\ ~up /\ up' = TRUE /\ arm' = Armed /\ since' = full
           /\ UNCHANGED <<kind, dated, full, left, back, stepped, fired>>
           /\ PrintT("VBROW:" \o kind \o "|" \o (IF dated THEN "dated" ELSE "undated")
                     \o "|" \o ToString(full) \o "|" \o ToString(RowLeft) \o "|" \o ToString(arm'))
Fire == /\ up /\ ~fired /\ arm = 0 /\ fired' = TRUE
        /\ UNCHANGED <<kind, dated, full, left, arm, back, stepped, up, since>>
Next == Time \/ Crash \/ StepClock \/ Restart \/ Fire \/ (fired /\ UNCHANGED vars)

\* A process that keeps crashing still gets to fire a timer that is due often enough.
Spec == Init /\ [][Next]_vars /\ WF_vars(Time) /\ WF_vars(Restart) /\ SF_vars(Fire)

TypeOK == /\ kind \in {"Wait", "Ask", "Retry"} /\ dated \in BOOLEAN /\ full \in Full
          /\ left \in Low..full /\ arm \in 0..Length /\ since \in 0..Length
          /\ back \in -MaxStep..MaxStep /\ stepped \in BOOLEAN
          /\ up \in BOOLEAN /\ fired \in BOOLEAN

\* A restart does not move a deadline: with an honest clock the timer never fires
\* early, and at most one unit late because the wall clock drops the fraction.
DeadlineKept == (up /\ dated /\ ~stepped) =>
                   /\ arm <= Max(left, 0) + 1
                   /\ (~fired => arm >= left)
\* A clock set back never leaves more than one full length after a restart.
NeverPastFullLength == up => arm <= since
\* A row whose deadline the wall clock has passed is due at once.
Overdue == [][(Restart /\ dated /\ left + back < 0) => arm' = 0]_vars
\* However often the process restarts, a recorded deadline is reached.
Reached == dated ~> fired
====
