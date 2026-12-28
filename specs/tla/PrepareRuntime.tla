------------------------- MODULE PrepareRuntime -------------------------
EXTENDS TLC, Sequences
\* IPC submission after startup. Observe installed names through admission.
\* Both inputs always enabled, no fairness or liveness claim.
VARIABLES installed, seen
vars == <<installed, seen>>
Init == /\ installed = {} /\ seen = {}
PrepareRuntime(name) ==
    /\ seen' = seen \cup {name}
    /\ installed' = installed \cup ({name} \cap {"present"})
    /\ PrintT("VBROW:" \o ToString("present" \in installed) \o "|" \o name
              \o "|" \o ToString("present" \in installed')
              \o "|" \o ToString("missing" \in installed'))
Names == {"present", "missing"}
Next == \E name \in Names: PrepareRuntime(name)
Spec == Init /\ [][Next]_vars
TypeOK == installed \subseteq Names /\ seen \subseteq Names
KeepAvailable == ("present" \in seen) => ("present" \in installed)
OnlyRequestedAndPresent == installed \subseteq (seen \cap {"present"})
====
