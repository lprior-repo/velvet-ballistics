---- MODULE OwnedContinuation ----
EXTENDS Naturals, TLC, Sequences
\* An owned Collect has delivered all pages. Its finalization is pending or committed.
VARIABLES phase, cut, fault, decoded, verdict, finishes, exits
vars == <<phase, cut, fault, decoded, verdict, finishes, exits>>
Cuts == {"Before", "After"}
Early == {"Limit", "Version", "Truncated", "Trailing", "Digest", "Sequence", "Attempt"}
Late == {"Boundary", "Root"}
Faults == Early \cup Late \cup {"Clean"}
Init == /\ phase = "Live" /\ cut \in Cuts /\ fault = "Clean"
        /\ decoded = FALSE /\ verdict = "Pending" /\ finishes = 0 /\ exits = 0
Capture == /\ phase = "Live" /\ phase' = "Captured"
           /\ UNCHANGED <<cut, fault, decoded, verdict, finishes, exits>>
Read == /\ phase = "Captured" /\ fault' \in Faults
        /\ decoded' = (fault' \notin Early)
        /\ phase' = IF decoded' THEN "Decode" ELSE "Done"
        /\ verdict' = IF decoded' THEN "Pending" ELSE fault'
        /\ UNCHANGED <<cut, finishes, exits>>
Validate == /\ phase = "Decode"
            /\ verdict' = IF fault \in Late THEN fault ELSE "Restored"
            /\ phase' = IF verdict' = "Restored" THEN "Resume" ELSE "Done"
            /\ UNCHANGED <<cut, fault, decoded, finishes, exits>>
Resume == /\ phase = "Resume" /\ phase' = "Done"
          /\ finishes' = IF cut = "Before" THEN 1 ELSE 0
          /\ exits' = 1 /\ UNCHANGED <<cut, fault, decoded, verdict>>
Report == /\ phase = "Done"
          /\ PrintT("VBROW:" \o cut \o "|" \o fault \o "|" \o ToString(decoded)
                    \o "|" \o verdict \o "|" \o ToString(finishes) \o "|" \o ToString(exits))
          /\ UNCHANGED vars
Next == Capture \/ Read \/ Validate \/ Resume \/ Report
Spec == Init /\ [][Next]_vars
Preflight == decoded => fault \notin Early
Authority == verdict = "Restored" => fault = "Clean"
ExactlyOnce == phase = "Done" =>
    IF fault = "Clean" THEN /\ verdict = "Restored" /\ exits = 1
                            /\ finishes + (IF cut = "After" THEN 1 ELSE 0) = 1
    ELSE /\ verdict = fault /\ exits = 0 /\ finishes = 0
====
