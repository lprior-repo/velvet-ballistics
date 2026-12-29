---- MODULE TerminalRollback ----
EXTENDS TLC, Sequences

\* One valid durable checkpoint. A fresh shard lacks the old in-memory
\* terminal marker. Either shard can admit the retry before the write fails.
VARIABLES prior, phase, marker, ticket
vars == <<prior, phase, marker, ticket>>
Init == /\ prior \in BOOLEAN /\ marker = prior
        /\ phase = "queued" /\ ticket = FALSE
Admit == /\ phase = "queued" /\ phase' = "installed"
         /\ marker' = FALSE /\ UNCHANGED <<prior, ticket>>
Publish == /\ phase = "installed" /\ phase' = "accepted"
           /\ ticket' = TRUE /\ UNCHANGED <<prior, marker>>
Refuse == /\ phase = "installed" /\ phase' = "refused"
          /\ marker' = prior /\ UNCHANGED <<prior, ticket>>
Done == phase \in {"accepted", "refused"}
Next == Admit \/ Publish \/ Refuse \/ (Done /\ UNCHANGED vars)
Rollback == /\ marker = (prior /\ phase \in {"queued", "refused"})
            /\ ticket = (phase = "accepted")
Bit(b) == IF b THEN "1" ELSE "0"
Emit == ~Done \/ PrintT("VBROW:" \o Bit(prior) \o "|" \o phase \o "|" \o Bit(marker) \o "|" \o Bit(ticket))
====
