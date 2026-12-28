
---- MODULE StepState ----

EXTENDS Integers, FiniteSets, Sequences, TLC

CONSTANT StepId

VARIABLES
    step_state

StateNames == {"Pending", "Running", "Succeeded", "Failed",
               "Skipped", "Waiting", "Asking", "Cancelled"}

TerminalStates == {"Succeeded", "Failed", "Cancelled", "Skipped"}

ValidNext(source) ==
    CASE source = "Pending"  -> {"Running", "Succeeded", "Failed", "Cancelled", "Skipped"}
      [] source = "Running"  -> {"Succeeded", "Failed", "Waiting", "Asking", "Cancelled", "Skipped"}
      [] source = "Waiting"  -> {"Running"}
      [] source = "Asking"  -> {"Running"}
      [] source = "Succeeded" -> {"Pending"}
      [] OTHER              -> {}

IsValidTransition(source, next) ==
    \/ source = next
    \/ next \in ValidNext(source)

TypeInvariant ==
    \A step \in StepId : step_state[step] \in StateNames

TerminalStateBlocksOutwardTransitions ==
    \A step \in StepId :
        step_state[step] \in TerminalStates
            => \A next \in StateNames :
                IsValidTransition(step_state[step], next) <=> (next = step_state[step] \/ (step_state[step] = "Succeeded" /\ next = "Pending"))

SucceededReentryOnlyToPending ==
    \A step \in StepId :
        step_state[step] = "Succeeded"
            => \A next \in StateNames :
                IsValidTransition("Succeeded", next) <=> (next = "Succeeded" \/ next = "Pending")

\* States that can be reached from a set of states in any number of steps.
RECURSIVE ReachFrom(_)
ReachFrom(set) ==
    LET grown == set \cup UNION {ValidNext(s) : s \in set}
    IN IF grown = set THEN set ELSE ReachFrom(grown)

\* A step that has not ended can still run, and can still succeed.
OpenStepCanFinish ==
    \A step \in StepId :
        step_state[step] \in {"Pending", "Running", "Waiting", "Asking"} =>
            {"Running", "Succeeded"} \subseteq ReachFrom({step_state[step]})


Init ==
    /\ step_state = [step \in StepId |-> "Pending"]
    /\ \A from, to \in StateNames :
          PrintT("VBROW:" \o from \o "|" \o to \o "|" \o (IF IsValidTransition(from, to) THEN "1" ELSE "0"))

Tick(step) ==
    /\ step_state' = step_state

Transition(step, next) ==
    /\ IsValidTransition(step_state[step], next)
    /\ step_state' = [step_state EXCEPT ![step] = next]

Next ==
    \E step \in StepId :
        \/ Tick(step)
        \/ Transition(step, "Running")
        \/ Transition(step, "Succeeded")
        \/ Transition(step, "Failed")
        \/ Transition(step, "Cancelled")
        \/ Transition(step, "Skipped")
        \/ Transition(step, "Waiting")
        \/ Transition(step, "Asking")
        \/ Transition(step, "Pending")

Spec == Init /\ [][Next]_step_state

THEOREM Spec => []TypeInvariant
THEOREM Spec => []TerminalStateBlocksOutwardTransitions
THEOREM Spec => []SucceededReentryOnlyToPending
THEOREM Spec => []OpenStepCanFinish

====
