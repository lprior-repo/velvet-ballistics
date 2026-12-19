---- MODULE HttpBody ----
EXTENDS Naturals, Sequences, TLC
CONSTANT Limit
VARIABLES declared, used, phase
vars == <<declared, used, phase>>
None == Limit + 1
Remaining == Limit - used
Fits == declared = None \/ declared = used
Init == /\ declared \in 0..None /\ used = 0 /\ phase = "Read"

Complete(op, n, result) ==
    /\ phase = "Read" /\ UNCHANGED declared
    /\ phase' = result
    /\ used' = IF result = "Read" THEN used + n ELSE used
    /\ PrintT("VBROW:" \o ToString(declared) \o "|" \o ToString(used) \o "|" \o ToString(Remaining + 1)
              \o "|" \o op \o "|" \o ToString(n) \o "|" \o phase' \o "|" \o ToString(used'))
Read == \/ \E n \in 1..(Remaining + 1) : Complete("Chunk", n, IF n > Remaining THEN "BodyLimit" ELSE "Read")
        \/ Complete("Eof", 0, IF Fits THEN "Done" ELSE "Transport")
        \/ Complete("TimedOut", 0, "Timeout")
        \/ Complete("WouldBlock", 0, "Timeout")
        \/ Complete("Reset", 0, "Transport")
Next == Read \/ (phase # "Read" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Read)
Safe == /\ used \in 0..Limit /\ declared \in 0..None
        /\ phase \in {"Read", "Done", "Timeout", "Transport", "BodyLimit"}
        /\ (phase = "Done" => Fits)
RefusalAtomic == [][phase' \in {"BodyLimit", "Transport", "Timeout"} => used' = used]_vars
Progress == <> (phase # "Read")
====
