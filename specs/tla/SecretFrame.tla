---- MODULE SecretFrame ----
EXTENDS Sequences, TLC
\* One synchronous initialize_secret_frame call. Each slot is relative to
\* its own requirement symbol. Missing means the SECOND name is unavailable.
\* No journal, yield or crash boundary. Safety only, no fairness assumed.
VARIABLES availability, first, second, a, b, result
vars == <<availability, first, second, a, b, result>>
Slots == {"Empty", "Secret", "Clean", "Wrong"}
Valid == {"Empty", "Secret"}
Init == /\ availability \in {"Present", "Missing"}
        /\ first \in Slots /\ second \in Slots
        /\ a = first /\ b = second /\ result = "Ready"
SecretRequirementSlot ==
    /\ result = "Ready"
    /\ UNCHANGED <<availability, first, second>>
    /\ LET start == availability = "Present"
           proceed == start /\ a \in Valid
       IN /\ a' = IF start /\ a = "Empty" THEN "Secret" ELSE a
          /\ b' = IF proceed /\ b = "Empty" THEN "Secret" ELSE b
          /\ result' = IF ~start THEN "Unavailable"
                       ELSE IF proceed /\ b \in Valid THEN "Accepted" ELSE "Conflict"
    /\ PrintT("VBROW:" \o availability \o "|" \o first \o "|" \o second \o "|"
              \o result' \o "|" \o a' \o "|" \o b')
Next == SecretRequirementSlot \/ (result # "Ready" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == a \in Slots /\ b \in Slots /\ result \in {"Ready", "Unavailable", "Accepted", "Conflict"}
PresenceFirst == result # "Ready" /\ availability = "Missing" =>
    result = "Unavailable" /\ a = first /\ b = second
ExactBinding == result # "Ready" /\ availability = "Present" /\ first \in Valid /\ second \in Valid =>
    result = "Accepted" /\ a = "Secret" /\ b = "Secret"
StopAtConflict == result # "Ready" /\ availability = "Present" /\ (first \notin Valid \/ second \notin Valid) =>
    result = "Conflict" /\ b = second /\ a = (IF first \in Valid THEN "Secret" ELSE first)
====
