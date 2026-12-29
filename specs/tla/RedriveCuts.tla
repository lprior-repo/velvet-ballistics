---- MODULE RedriveCuts ----
EXTENDS Naturals, Sequences, TLC
VARIABLES rows, live, legacy, crashed, probe
A == INSTANCE AttemptTracking WITH RunId <- {1}, StepId <- {1}, ActionId <- {1},
    MaxAttempts <- 2, MaxEvents <- 12, journal <- rows, latest_attempt <- live,
    pending <- live, stale_request <- probe
R == INSTANCE RecoveryCuts WITH Crashes <- 1, case <- legacy, journal <- rows,
    run <- live, up <- crashed, stuck <- crashed, log <- rows, reply <- probe

\* Begin immediately behind a granted gate. X alone is an incomplete batch,
\* not authority to dispatch. K is the checkpoint behind a terminal failure F.
Init == /\ legacy \in BOOLEAN
        /\ rows = <<<<"G", 1>>>>
        /\ live = [ticket |-> <<1,0,0>>, pending |-> FALSE, epoch |-> 1, approval |-> 1]
        /\ crashed = FALSE /\ probe = "none"
t == live.ticket
kind == rows[Len(rows)][1]
Write(k, data, state) ==
    /\ rows' = Append(rows, <<k,data>>)
    /\ live' = state /\ crashed' = FALSE /\ probe' = "none"
    /\ UNCHANGED legacy
\* B (StepStarted) changes the run epoch before S mints the ticket.
Begin(epoch) == Write("B", epoch, [live EXCEPT !.epoch = epoch,
                   !.approval = IF epoch = live.epoch THEN @ ELSE 0])
Schedule(ticket) == Write("S", ticket, [live EXCEPT !.ticket = ticket, !.pending = TRUE])
Drive ==
    \/ kind = "G" /\ Begin(1)
    \/ kind = "B" /\ Schedule(IF t[3] = 0 THEN A!FreshCall(1,0)
                              ELSE IF live.epoch = t[1] THEN A!WithinCall(t)
                              ELSE IF legacy THEN <<2,2,3>> ELSE A!FreshCall(2,t[3]))
    \/ kind = "S" /\ Write("X", t, [live EXCEPT !.pending = FALSE])
    \/ kind = "X" /\ t[2] < 2 /\ Begin(t[1])
    \/ kind = "X" /\ t[2] = 2 /\ Write("F", t[1], live)
    \/ kind = "F" /\ Write("K", t[1]+1, live)
    \/ kind = "K" /\ t[1] = 1 /\ Begin(2)
Crash == /\ ~crashed /\ crashed' = TRUE /\ live' = R!CutState(rows)
         /\ UNCHANGED <<rows,legacy,probe>>
         /\ PrintT("VBROW:" \o (IF legacy THEN "old" ELSE "new") \o "|" \o ToString(Len(rows))
              \o "|" \o kind \o "|" \o ToString(live'.epoch) \o "|" \o ToString(live'.ticket[2]))
Late == /\ live.pending /\ t[1] = 2 /\ probe = "none"
        /\ probe' \in {"callback", "approval"}
        /\ live' = IF probe' = "callback"
                   THEN [live EXCEPT !.pending = ~A!AcceptCallback(t, <<1,t[2],t[2]>>)]
                   ELSE [live EXCEPT !.approval = IF A!CanApprove(t[1],1) THEN 1 ELSE 0]
        /\ UNCHANGED <<rows,legacy,crashed>>
Next == Drive \/ Crash \/ Late \/ (kind = "K" /\ t[1] = 2 /\ UNCHANGED <<rows,live,legacy,crashed,probe>>)
ReplayMatches == live = R!CutState(rows)
Budget == /\ t[2] <= 2
          /\ (t[3] = 3 => t = <<2, IF legacy THEN 2 ELSE 1, 3>>)
          /\ (t[3] = 4 => ~legacy /\ t = <<2,2,4>>)
NoLeak == live.epoch = 2 => live.approval = 0 /\ (kind = "S" => live.pending)
====
