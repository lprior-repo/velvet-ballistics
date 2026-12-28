---- MODULE TerminalCommit ----
(* Every path that ends a run in failure appends one batch: the events the
   path adds (P), RunFailed (F) and the retry checkpoint (K). A budget without
   room for P drops P, never F or K. A run that no retry could accept gets F
   alone and a reason in memory. A refused batch changes nothing, and the same
   failure can be tried again. Cleanup runs only after the batch is durable.
   A crash loses memory; recovery restores the fence counter from the highest
   journaled fence, and an operator retry restarts a failed run from K. *)
EXTENDS Naturals, Sequences, TLC

CONSTANTS MaxFence, MaxCrashes

VARIABLES path, budget, checkpoint, journal, phase, failed, durableK, home,
          quota, armed, reason, fence, counter, crashes

config == <<path, budget, checkpoint>>
durable == <<failed, durableK, fence>>
memory == <<home, quota, armed, reason, counter>>
vars == <<config, journal, phase, durable, memory, crashes>>

Paths == {"expiry", "drive", "action", "retry", "ask", "gate", "command", "wait"}
Withheld == {"no_admission", "exhausted", "unencodable", "step", "state", "history"}

(* The events a path journals before RunFailed. *)
Prefix(p) == CASE p = "drive" -> "E" [] p \in {"action", "retry"} -> "A"
               [] p = "ask" -> "T" [] p = "gate" -> "D" [] OTHER -> ""

(* The journal budget lives in the admission. The command path is taken only
   when the command itself did not fit. A due wait without a successor step
   fails again on every retry, so it is the path whose step refuses one. *)
Possible(p, b, c) == /\ (p = "command" => b = "over")
                     /\ (p = "wait" <=> c = "step")
                     /\ (c = "no_admission" =>
                           b = "fits" /\ p \notin {"expiry", "retry", "command"})

Init == /\ path \in Paths /\ budget \in {"fits", "over"}
        /\ checkpoint \in {"ready"} \cup Withheld
        /\ Possible(path, budget, checkpoint)
        /\ journal \in {"accept", "refuse"}
        /\ phase = "live" /\ failed = FALSE /\ durableK = FALSE
        /\ home = "map" /\ quota = TRUE /\ armed = TRUE /\ reason = "none"
        /\ fence = 0 /\ counter = 0 /\ crashes = 0

(* The next ticket takes the fence after the counter, not after the journal. *)
Mint == /\ phase \in {"live", "retried"} /\ fence < MaxFence /\ counter < MaxFence
        /\ fence' = counter + 1 /\ counter' = counter + 1
        /\ UNCHANGED <<config, journal, phase, failed, durableK, home, quota,
                       armed, reason, crashes>>
        /\ PrintT("VBROW:mint|" \o ToString(fence) \o "|" \o ToString(fence'))

Batch == (IF budget = "fits" THEN Prefix(path) ELSE "")
         \o (IF checkpoint = "ready" THEN "FK" ELSE "F")

Row(result, writes, why) ==
    PrintT("VBROW:commit|" \o path \o "|" \o budget \o "|" \o checkpoint \o "|"
           \o journal \o "|" \o result \o "|" \o Batch \o "|" \o writes \o "|" \o why)

Commit == /\ phase = "live" /\ journal = "accept"
          /\ phase' = "committed" /\ failed' = TRUE
          /\ durableK' = (checkpoint = "ready")
          /\ reason' = IF checkpoint = "ready" THEN "none" ELSE checkpoint
          /\ UNCHANGED <<config, journal, home, quota, armed, fence, counter, crashes>>
          /\ Row("Ok", Batch, reason')

Refuse == /\ phase = "live" /\ journal = "refuse"
          /\ phase' = "refused"
          /\ UNCHANGED <<config, journal, durable, memory, crashes>>
          /\ Row("Full", "", "none")

(* The journal accepts writes again and the failure is offered once more. *)
Heal == /\ phase = "refused" /\ journal' = "accept" /\ phase' = "live"
        /\ UNCHANGED <<config, durable, memory, crashes>>

Cleanup == /\ phase = "committed" /\ phase' = "cleaned"
           /\ home' = "gone" /\ quota' = FALSE /\ armed' = FALSE
           /\ UNCHANGED <<config, journal, durable, reason, counter, crashes>>

Crash == /\ crashes < MaxCrashes /\ phase # "crashed"
         /\ phase' = "crashed" /\ crashes' = crashes + 1
         /\ home' = "gone" /\ quota' = FALSE /\ armed' = FALSE
         /\ reason' = "none" /\ counter' = 0
         /\ UNCHANGED <<config, journal, durable>>

Recover == /\ phase = "crashed"
           /\ phase' = IF failed THEN "ended" ELSE "live"
           /\ home' = (IF failed THEN "gone" ELSE "map")
           /\ quota' = ~failed /\ armed' = ~failed
           /\ counter' = fence
           /\ UNCHANGED <<config, journal, durable, reason, crashes>>

(* An operator retry. It needs the durable checkpoint. *)
Retry == /\ phase = "ended" /\ durableK
         /\ phase' = "retried" /\ home' = "map" /\ quota' = TRUE
         /\ UNCHANGED <<config, journal, durable, armed, reason, counter, crashes>>

Next == Mint \/ Commit \/ Refuse \/ Heal \/ Cleanup \/ Crash \/ Recover \/ Retry
        \/ (phase \in {"cleaned", "ended", "retried"} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
        /\ WF_vars(Commit \/ Refuse) /\ WF_vars(Heal) /\ WF_vars(Cleanup) /\ WF_vars(Recover)

TypeOK == /\ Possible(path, budget, checkpoint) /\ journal \in {"accept", "refuse"}
          /\ phase \in {"live", "refused", "committed", "cleaned", "crashed", "ended", "retried"}
          /\ failed \in BOOLEAN /\ durableK \in BOOLEAN
          /\ home \in {"map", "gone"} /\ quota \in BOOLEAN /\ armed \in BOOLEAN
          /\ reason \in {"none"} \cup Withheld
          /\ fence \in 0..MaxFence /\ counter \in 0..MaxFence /\ crashes \in 0..MaxCrashes

(* A durable failure can be retried unless no retry could ever accept it. *)
FailedIsRetryable == failed => (durableK <=> checkpoint = "ready")

(* The shard that failed the run knows why there is no checkpoint. *)
WithheldHasReason == phase \in {"committed", "cleaned"} =>
                       (reason = "none" <=> durableK)

NoAbsentQuota == home = "gone" => ~quota

(* A run without a durable failure is whole, whatever the journal refused. *)
RefusalKeepsRun == phase \in {"live", "refused"} =>
                     ~failed /\ home = "map" /\ quota /\ armed

(* Each journaled fence exceeds every earlier one. *)
FencesGrow == [][fence' # fence => fence' > fence]_vars

FailureEnds == <>(phase \in {"cleaned", "ended", "retried"})
====
