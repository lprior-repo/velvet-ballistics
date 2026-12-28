---- MODULE StartupIsolation ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

(* A server recovers its stored runs one by one and then serves. The engine holds
   Places runs. A sound run that finds it full waits, and at most WaitLimit runs
   wait. What a run is:
     "Live"    sound and unfinished,
     "Over"    finished, failed or cancelled,
     "Overdue" its lifetime ended while no server ran, or while it waited,
     "Unfit"   refused for a reason that the old server knew,
     "Damaged" refused for any other reason: a row that does not decode, a gap, a
               gate id used twice, a gate decision that the rules now refuse.
   The store may fail for good at any time; from then on no run can be read.
   Rule "old" stopped at a damaged run and set a sound run aside when the engine
   was full. *)
CONSTANTS Runs, Places, WaitLimit, Rule
Kinds == {"Live", "Over", "Overdue", "Unfit", "Damaged"}
VARIABLES kind, first, storeFailed, todo, active, waiting, done, aside, failedNow, state, starts
vars == <<kind, first, storeFailed, todo, active, waiting, done, aside, failedNow, state, starts>>

Outcome(r) ==
    CASE storeFailed -> "Broken"
      [] kind[r] = "Over" -> "AlreadyTerminal"
      [] Cardinality(active) >= Places -> "NoPlace"
      [] kind[r] = "Overdue" -> "Expired"
      [] kind[r] = "Damaged" -> IF Rule = "old" THEN "Broken" ELSE "Refused"
      [] kind[r] = "Unfit" -> "Refused"
      [] OTHER -> "Resumed"

Step(o, canWait) ==
    CASE o \in {"Resumed", "AlreadyTerminal"} -> "Next"
      [] o = "Expired" -> "FailRun"
      [] o = "NoPlace" /\ canWait /\ Rule = "new" -> "Wait"
      [] o \in {"Refused", "NoPlace"} -> "SetAside"
      [] OTHER -> "Stop"

Init == /\ kind \in [Runs -> Kinds] /\ first = kind
        /\ storeFailed = FALSE /\ todo = Runs /\ active = {} /\ waiting = <<>>
        /\ done = {} /\ aside = {} /\ failedNow = {} /\ state = "Starting" /\ starts = 1

(* Settles one run. `left` is the waiting list without it. *)
Settle(r, left) ==
    LET outcome == Outcome(r)
        room == Len(left) < WaitLimit
        step == Step(outcome, room) IN
    /\ active' = IF outcome = "Resumed" THEN active \cup {r} ELSE active
    /\ waiting' = IF step = "Wait" THEN Append(left, r) ELSE left
    /\ aside' = IF step = "SetAside" THEN aside \cup {r} ELSE aside
    /\ failedNow' = IF step = "FailRun" THEN failedNow \cup {r} ELSE failedNow
    /\ kind' = IF step = "FailRun" THEN [kind EXCEPT ![r] = "Over"] ELSE kind
    /\ state' = IF step = "Stop" THEN "Stopped" ELSE state
    /\ PrintT("VBROW:" \o outcome \o "|" \o (IF room THEN "Room" ELSE "Full") \o "|" \o step)
    /\ UNCHANGED <<first, storeFailed, done, starts>>

Recover(r) == /\ state = "Starting" /\ r \in todo /\ todo' = todo \ {r}
              /\ Settle(r, waiting)
Serve == /\ state = "Starting" /\ todo = {} /\ state' = "Serving"
         /\ UNCHANGED <<kind, first, storeFailed, todo, active, waiting, done, aside, failedNow, starts>>
FillPlace == /\ state = "Serving" /\ waiting # <<>> /\ Cardinality(active) < Places
             /\ Settle(Head(waiting), Tail(waiting)) /\ UNCHANGED todo
EndRun(r) == /\ state # "Stopped" /\ r \in active
             /\ active' = active \ {r} /\ done' = done \cup {r}
             /\ kind' = [kind EXCEPT ![r] = "Over"]
             /\ UNCHANGED <<first, storeFailed, todo, waiting, aside, failedNow, state, starts>>
Outlive(r) == /\ state = "Serving" /\ r \in {waiting[i] : i \in DOMAIN waiting} /\ kind[r] = "Live"
              /\ kind' = [kind EXCEPT ![r] = "Overdue"] /\ first' = [first EXCEPT ![r] = "Overdue"]
              /\ UNCHANGED <<storeFailed, todo, active, waiting, done, aside, failedNow, state, starts>>
FailStore == /\ ~storeFailed /\ state # "Stopped" /\ storeFailed' = TRUE
             /\ UNCHANGED <<kind, first, todo, active, waiting, done, aside, failedNow, state, starts>>
(* A second start sees what the first one wrote. *)
Restart == /\ state = "Serving" /\ starts = 1 /\ starts' = 2 /\ state' = "Starting" /\ todo' = Runs
           /\ active' = {} /\ waiting' = <<>> /\ done' = {} /\ aside' = {} /\ failedNow' = {}
           /\ first' = kind /\ UNCHANGED <<kind, storeFailed>>

Startup == Serve \/ (\E r \in Runs : Recover(r))
Idle == (state = "Stopped" \/ (state = "Serving" /\ waiting = <<>>)) /\ UNCHANGED vars
Next == Startup \/ FillPlace \/ (\E r \in Runs : EndRun(r) \/ Outlive(r)) \/ FailStore \/ Restart \/ Idle
Spec == Init /\ [][Next]_vars /\ WF_vars(Startup) /\ WF_vars(FillPlace)
        /\ \A r \in Runs : WF_vars(EndRun(r))

Waiting == {waiting[i] : i \in DOMAIN waiting}
TypeOK == /\ state \in {"Starting", "Serving", "Stopped"} /\ starts \in 1..2
          /\ todo \subseteq Runs /\ Waiting \subseteq Runs /\ Len(waiting) <= WaitLimit
          /\ Cardinality(active) <= Places

(* The server stops only for a cause that names no run. *)
StopNamesNoRun == state = "Stopped" => storeFailed

(* A healthy run is never refused because of another run. Only a run that not even
   the waiting list has room for is set aside, and those are counted. *)
Sound == {r \in Runs : first[r] = "Live"}
HealthyRunsAreKept ==
    /\ \A r \in Sound \ todo : r \in active \cup done \cup Waiting \cup aside \/ state = "Stopped"
    /\ Cardinality(aside \cap Sound) + Places + WaitLimit <= Cardinality(Runs)
       \/ aside \cap Sound = {}

(* Everything that was not kept is named, and nothing is both kept and named. *)
RefusedRunsAreNamed == state = "Serving" =>
    /\ {r \in Runs : first[r] \in {"Unfit", "Damaged"}} \subseteq aside \cup Waiting
    /\ aside \cap (active \cup done \cup Waiting \cup failedNow) = {}
(* A run that is set aside stays in the journal exactly as it was found. *)
SetAsideRunsAreUntouched == \A r \in aside : kind[r] = first[r]

(* A run that outlived its budget ends as failed. It is not dropped without a word: until it
   is failed it is still to be read, waits for a place, or is named. *)
OverdueRunsAreFailed == \A r \in Runs : first[r] = "Overdue" /\ state # "Stopped" =>
    /\ r \in todo \cup Waiting \cup failedNow \cup aside
    /\ (r \in failedNow) = (kind[r] = "Over")
ExpiryHappensOnce == starts = 2 => \A r \in failedNow : first[r] = "Overdue"

Progress == <>(state \in {"Serving", "Stopped"})
WaitingRunsGetIn == \A r \in Runs : r \in Waiting ~> (r \notin Waiting \/ state = "Stopped")
====
