---- MODULE StartupIsolation ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

(* Startup recovers every stored run once. One run that cannot be resumed is
   set aside, an overdue run is failed durably, and only untrustworthy storage
   or a refusal that changed something stops the server. *)
CONSTANT Runs
Outcomes == {"Resumed", "AlreadyTerminal", "Expired", "Refused", "Broken"}
VARIABLES outcome, dirty, todo, resumed, failed, aside, state, starts
vars == <<outcome, dirty, todo, resumed, failed, aside, state, starts>>

Step(o, unchanged) ==
    CASE o \in {"Resumed", "AlreadyTerminal"} -> "Next"
      [] o = "Expired" /\ unchanged -> "FailRun"
      [] o = "Refused" /\ unchanged -> "SetAside"
      [] OTHER -> "Stop"

Init == /\ outcome \in [Runs -> Outcomes]
        /\ dirty \in SUBSET {r \in Runs : outcome[r] \in {"Expired", "Refused"}}
        /\ Cardinality(dirty) <= 1
        /\ todo = Runs /\ resumed = {} /\ failed = {} /\ aside = {} /\ state = "Starting" /\ starts = 1

Recover(r) ==
    LET step == Step(outcome[r], r \notin dirty) IN
    /\ state = "Starting" /\ r \in todo /\ todo' = todo \ {r}
    /\ resumed' = IF outcome[r] = "Resumed" THEN resumed \cup {r} ELSE resumed
    /\ failed' = IF step = "FailRun" THEN failed \cup {r} ELSE failed
    /\ aside' = IF step = "SetAside" THEN aside \cup {r} ELSE aside
    /\ outcome' = IF step = "FailRun" THEN [outcome EXCEPT ![r] = "AlreadyTerminal"] ELSE outcome
    /\ state' = IF step = "Stop" THEN "Stopped" ELSE state
    /\ PrintT("VBROW:" \o outcome[r] \o "|" \o (IF r \in dirty THEN "Changed" ELSE "Unchanged") \o "|" \o step)
    /\ UNCHANGED <<dirty, starts>>

Serve == /\ state = "Starting" /\ todo = {} /\ state' = "Serving"
         /\ UNCHANGED <<outcome, dirty, todo, resumed, failed, aside, starts>>
(* A second start sees what the first one wrote. *)
Restart == /\ state = "Serving" /\ starts = 1 /\ starts' = 2 /\ state' = "Starting" /\ todo' = Runs
           /\ resumed' = {} /\ failed' = {} /\ aside' = {} /\ UNCHANGED <<outcome, dirty>>

Work == Serve \/ (\E r \in Runs : Recover(r))
Next == Work \/ Restart \/ (state \in {"Serving", "Stopped"} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Work)

TypeOK == /\ state \in {"Starting", "Serving", "Stopped"} /\ todo \subseteq Runs /\ starts \in 1..2
StopHasACause == state = "Stopped" => \E r \in Runs : outcome[r] = "Broken" \/ r \in dirty
Isolation == state = "Serving" => /\ resumed = {r \in Runs : outcome[r] = "Resumed"}
                                 /\ aside = {r \in Runs : outcome[r] = "Refused"}
ExpiryHappensOnce == starts = 2 => failed = {}
Progress == <>(state \in {"Serving", "Stopped"})
====
