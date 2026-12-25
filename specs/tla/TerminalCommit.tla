---- MODULE TerminalCommit ----
(* A run failure is committed as one batch: RunFailed and its RetryCheckpoint.
   A refusing journal refuses the whole batch. Cleanup releases the checkout,
   the quota and the frame after a durable terminal event. Recovery restores
   the fence counter from the highest journaled fence. *)
EXTENDS Naturals, TLC, Sequences

CONSTANTS MaxFence, MaxCrashes

VARIABLES cfg, phase, durableFail, durableCp, checkedOut, quota, runsMap,
          fence, counter, crashes

vars == <<cfg, phase, durableFail, durableCp, checkedOut, quota, runsMap,
          fence, counter, crashes>>

Phases == {"live", "committed", "refused", "cleaned", "crashed", "recovered"}

TypeOK == /\ cfg \in {"accept", "refuse"}
          /\ phase \in Phases
          /\ durableFail \in BOOLEAN /\ durableCp \in BOOLEAN
          /\ checkedOut \in BOOLEAN /\ quota \in BOOLEAN /\ runsMap \in BOOLEAN
          /\ fence \in 0..MaxFence /\ counter \in 0..MaxFence
          /\ crashes \in 0..MaxCrashes

Init == /\ cfg \in {"accept", "refuse"}
        /\ phase = "live"
        /\ durableFail = FALSE /\ durableCp = FALSE
        /\ checkedOut = TRUE /\ quota = TRUE /\ runsMap = FALSE
        /\ fence = 0 /\ counter = 0 /\ crashes = 0

(* A fresh fence after the counter; the production kernel refuses exhaustion. *)
Mint == /\ phase = "live" /\ checkedOut /\ fence < MaxFence
        /\ fence' = fence + 1 /\ counter' = fence + 1
        /\ UNCHANGED <<cfg, phase, durableFail, durableCp, checkedOut, quota,
                       runsMap, crashes>>

(* The whole batch is appended or refused. A refused batch hands the state back. *)
Commit == /\ phase = "live" /\ checkedOut
          /\ IF cfg = "accept"
             THEN /\ durableFail' = TRUE /\ durableCp' = TRUE
                  /\ phase' = "committed"
                  /\ UNCHANGED <<checkedOut, runsMap>>
             ELSE /\ durableFail' = durableFail /\ durableCp' = durableCp
                  /\ phase' = "refused"
                  /\ checkedOut' = FALSE /\ runsMap' = TRUE
          /\ UNCHANGED <<cfg, quota, fence, counter, crashes>>
          /\ PrintT("VBROW:commit|" \o cfg \o "|" \o phase' \o "|" \o ToString(durableFail') \o "|"
                     \o ToString(durableCp') \o "|" \o ToString(checkedOut') \o "|"
                     \o ToString(runsMap') \o "|" \o ToString(fence))

(* Cleanup after a durable terminal event always completes. *)
Cleanup == /\ phase = "committed"
           /\ phase' = "cleaned" /\ checkedOut' = FALSE /\ quota' = FALSE
           /\ runsMap' = FALSE
           /\ UNCHANGED <<cfg, durableFail, durableCp, fence, counter, crashes>>
           /\ PrintT("VBROW:cleanup|" \o cfg \o "|" \o phase' \o "|" \o ToString(checkedOut') \o "|"
                     \o ToString(quota') \o "|" \o ToString(runsMap'))

(* A crash loses memory: checkout, quota and the run map. *)
Crash == /\ crashes < MaxCrashes /\ phase # "crashed"
         /\ phase' = "crashed" /\ crashes' = crashes + 1
         /\ checkedOut' = FALSE /\ quota' = FALSE /\ runsMap' = FALSE
         /\ UNCHANGED <<cfg, durableFail, durableCp, fence, counter>>

(* Recovery restores the counter from the highest journaled fence. *)
Recover == /\ phase = "crashed"
           /\ phase' = IF durableFail THEN "recovered" ELSE "live"
           /\ counter' = fence
           /\ checkedOut' = ~durableFail /\ quota' = ~durableFail
           /\ UNCHANGED <<cfg, durableFail, durableCp, fence, runsMap, crashes>>

(* Terminal phases stutter once the crash budget is spent. *)
Done == /\ phase \in {"cleaned", "refused", "recovered"} /\ crashes = MaxCrashes
        /\ UNCHANGED vars

Next == Mint \/ Commit \/ Cleanup \/ Crash \/ Recover \/ Done
Spec == Init /\ [][Next]_vars /\ WF_vars(Commit) /\ WF_vars(Cleanup) /\ WF_vars(Recover)

(* A durable failure always carries its checkpoint. *)
FailedImpliesCheckpoint == durableFail => durableCp

(* A run that is neither checked out nor in the run map holds no quota. *)
NoAbsentQuota == (~checkedOut /\ ~runsMap) => ~quota

(* A checkout is held only while the commit is in flight or durable and awaiting cleanup. *)
NoStrandedCheckout == checkedOut => phase \in {"live", "committed"}

(* The counter never trails the highest journaled fence. *)
CounterCoversFence == counter >= fence

(* Fences only grow. *)
FenceMonotone == [][fence' >= fence]_vars

(* Terminal work is eventually cleaned up. *)
Progress == <>(phase \in {"cleaned", "refused", "recovered"})

====
