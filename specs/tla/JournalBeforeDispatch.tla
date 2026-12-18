---- MODULE JournalBeforeDispatch ----
EXTENDS Naturals, Sequences, TLC

CONSTANT MaxAttempt
VARIABLES attempt, cut, phase, persisted, pending, queued
vars == <<attempt, cut, phase, persisted, pending, queued>>
Cuts == {"Refuse", "LostAck", "Ack", "Orphan"}
Init ==
    /\ attempt \in 1..MaxAttempt /\ cut \in Cuts
    /\ cut = "Orphan" => attempt > 1
    /\ phase = 0 /\ persisted = FALSE /\ pending = attempt - 1 /\ queued = FALSE

Bit(b) == IF b THEN "1" ELSE "0"
Emit(action) == PrintT("VBROW:" \o ToString(attempt) \o "|" \o cut \o "|" \o ToString(phase')
                      \o "|" \o action \o "|" \o Bit(persisted') \o "|" \o ToString(pending') \o "|" \o Bit(queued'))
Offer == /\ phase = 0 /\ phase' = 1 /\ UNCHANGED <<persisted, pending, queued>> /\ Emit("Offer")
Sync == /\ phase = 1 /\ cut \in {"Ack", "LostAck"} /\ phase' = 2 /\ persisted' = TRUE
        /\ UNCHANGED <<pending, queued>> /\ Emit("Sync")
Return ==
    /\ ((phase = 1 /\ cut \in {"Refuse", "Orphan"}) \/ phase = 2)
    /\ phase' = 3 /\ pending' = IF cut = "Ack" THEN attempt ELSE pending
    /\ UNCHANGED <<persisted, queued>>
    /\ Emit(IF pending' = attempt THEN "Publish" ELSE IF persisted THEN "LostAck" ELSE "Refuse")
Reopen == /\ phase = 3 /\ phase' = 4 /\ pending' = 0 /\ UNCHANGED <<persisted, queued>>
          /\ Emit(IF cut = "Orphan" THEN "ImportFailureOnly" ELSE "Reopen")
Recover ==
    /\ phase = 4 /\ UNCHANGED <<persisted, pending>>
    /\ IF cut = "Orphan"
       THEN /\ phase' = 6 /\ queued' = FALSE /\ Emit("Block")
       ELSE /\ phase' = 5 /\ queued' = TRUE /\ Emit("Enqueue")
Restore == /\ phase = 5 /\ queued /\ phase' = 6 /\ queued' = FALSE
           /\ persisted' = (persisted \/ attempt = 1)
           /\ pending' = IF persisted' THEN attempt ELSE attempt - 1
           /\ Emit(IF ~persisted /\ attempt = 1 THEN "Schedule" ELSE "Restore")
Next == /\ UNCHANGED <<attempt, cut>>
        /\ (Offer \/ Sync \/ Return \/ Reopen \/ Recover \/ Restore \/ (phase = 6 /\ UNCHANGED vars))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
TypeOK == /\ attempt \in 1..MaxAttempt /\ cut \in Cuts /\ phase \in 0..6
          /\ persisted \in BOOLEAN /\ pending \in 0..attempt /\ queued \in BOOLEAN
DispatchSafety == /\ (pending = attempt => persisted)
                  /\ (phase < 3 => pending = attempt - 1)
                  /\ (phase = 3 => pending = IF cut = "Ack" THEN attempt ELSE attempt - 1)
                  /\ (queued <=> phase = 5)
                  /\ (phase = 6 => pending = IF cut = "Orphan" THEN 0 ELSE IF cut = "Refuse" /\ attempt > 1 THEN attempt - 1 ELSE attempt)
CommitMonotone == [][persisted => persisted']_vars
FiniteProgress == <> (phase = 6)
====
