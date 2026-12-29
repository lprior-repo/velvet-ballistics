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
        /\ live = [ticket |-> <<1,0,0>>, pending |-> FALSE, approval |-> 1]
        /\ crashed = FALSE /\ probe = "none"
t == live.ticket
kind == rows[Len(rows)][1]
Write(k, data, state) ==
    /\ rows' = Append(rows, <<k,data>>)
    /\ live' = state /\ crashed' = FALSE /\ probe' = "none"
    /\ UNCHANGED legacy
Schedule(ticket) == Write("S", ticket, [ticket |-> ticket, pending |-> TRUE,
    approval |-> IF ticket[1] = t[1] THEN live.approval ELSE 0])
Drive ==
    \/ kind = "G" /\ Schedule(A!FreshCall(1,0))
    \/ kind = "S" /\ Write("X", t, [live EXCEPT !.pending = FALSE])
    \/ kind = "X" /\ t[2] < 2 /\ Schedule(A!WithinCall(t))
    \/ kind = "X" /\ t[2] = 2 /\ Write("F", t[1], live)
    \/ kind = "F" /\ Write("K", t[1]+1, live)
    \/ kind = "K" /\ t[1] = 1 /\ Schedule(IF legacy THEN <<2,2,3>> ELSE A!FreshCall(2,t[3]))
Crash == /\ ~crashed /\ crashed' = TRUE /\ live' = R!CutState(rows)
         /\ UNCHANGED <<rows,legacy,probe>>
         /\ PrintT("VBROW:" \o (IF legacy THEN "old" ELSE "new") \o "|" \o ToString(Len(rows))
              \o "|" \o kind \o "|" \o ToString(live'.ticket[1]) \o "|" \o ToString(live'.ticket[2]))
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
NoLeak == t[1] = 2 => live.approval = 0 /\ (kind = "S" => live.pending)
====
