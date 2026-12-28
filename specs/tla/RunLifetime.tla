---- MODULE RunLifetime ----
EXTENDS Naturals, Sequences, TLC

\* Who holds one run, from admission to the end of its lifetime. A tick checks the
\* run out, fails it when its lifetime is over, and hands it back when the journal
\* refuses the row. A restart takes the start time from the journal, so it does not
\* extend the lifetime; a run whose lifetime ended while the server was down is
\* refused by recovery and left to the caller. "tight" is a run with no journal
\* bytes left: its RunFailed row is written past the budget.
Budgets == {"wide", "tight"}
\* 0 at admission, 1 exactly at the deadline, 2 past it.
Clock == 0..2
Crashes == 1
Refusals == 1

VARIABLES budget, clock, place, quota, failedRows, refusals, crashes, path, reply
vars == <<budget, clock, place, quota, failedRows, refusals, crashes, path, reply>>

Init == /\ budget \in Budgets /\ clock = 0 /\ place = "Live" /\ quota = 1
        /\ failedRows = 0 /\ refusals = 0 /\ crashes = 0 /\ path = budget /\ reply = "-"
        /\ PrintT("VBROW:" \o budget \o "|-|Live|1|0")

Step(op) == /\ path' = path \o "," \o op
            /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o place' \o "|"
                      \o ToString(quota') \o "|" \o ToString(failedRows'))

Overdue == place = "Live" /\ clock = 2
Wait == /\ clock < 2 /\ clock' = clock + 1 /\ reply' = "-"
        /\ UNCHANGED <<budget, place, quota, failedRows, refusals, crashes>> /\ Step("wait")

\* Two idle ticks in a row show nothing new.
Tick == /\ Overdue \/ reply # "Ok"
        /\ reply' = "Ok"
        /\ IF Overdue
           THEN place' = "Terminal" /\ quota' = 0 /\ failedRows' = failedRows + 1
           ELSE UNCHANGED <<place, quota, failedRows>>
        /\ UNCHANGED <<budget, clock, refusals, crashes>> /\ Step("tick")
RefusedTick == /\ Overdue /\ refusals < Refusals /\ refusals' = refusals + 1
               /\ reply' = "Refused"
               /\ UNCHANGED <<budget, clock, place, quota, failedRows, crashes>> /\ Step("refuse")

Crash == /\ crashes < Crashes /\ crashes' = crashes + 1
         /\ place' = (IF place = "Live" /\ clock < 2 THEN "Live" ELSE "Absent")
         /\ quota' = (IF place' = "Live" THEN 1 ELSE 0)
         /\ reply' = (IF place' = "Live" THEN "Recovered"
                      ELSE IF place = "Live" THEN "Expired" ELSE "Over")
         /\ UNCHANGED <<budget, clock, failedRows, refusals>> /\ Step("crash")

Next == Wait \/ Tick \/ RefusedTick \/ Crash
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ budget \in Budgets /\ clock \in Clock /\ quota \in 0..1
          /\ place \in {"Live", "Terminal", "Absent"} /\ failedRows \in 0..2
          /\ refusals \in 0..Refusals /\ crashes \in 0..Crashes

\* No run ends early, and none ends twice.
OnlyAfterTheDeadline == failedRows > 0 => clock = 2
FailsOnce == failedRows <= 1
\* A run is gone from the shard only with its last row written, or because its
\* lifetime ended while the server was down.
NoRunIsLost == place # "Live" /\ failedRows = 0 =>
    place = "Absent" /\ crashes = 1 /\ clock = 2
\* The quota follows the run: held while the run is, given back when it goes.
QuotaFollowsTheRun == quota = 1 <=> place = "Live"
OverdueRunEnds == Overdue ~> place # "Live"
====
