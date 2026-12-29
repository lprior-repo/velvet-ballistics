---- MODULE ActionBoundary ----
EXTENDS Naturals, Sequences, TLC

\* fence: the shard refuses every token of the run but the one of its last ticket.
VARIABLES phase, path, retries, completeFaults, failFaults, journal, pending, queued, fence
vars == <<phase, path, retries, completeFaults, failFaults, journal, pending, queued, fence>>
Terminal == {"Completed", "Failed"}
Init == /\ phase = "Ready" /\ path = "" /\ journal = ""
        /\ retries = 0 /\ completeFaults = 0 /\ failFaults = 0
        /\ pending = FALSE /\ queued = TRUE /\ fence = FALSE

Bit(p) == IF p THEN "1" ELSE "0"
Emit(op, result, offered, writes, trace) ==
    /\ path' = path \o op /\ journal' = journal \o writes
    /\ PrintT("VBROW:" \o path' \o "|" \o result \o "|" \o offered \o "|" \o writes
              \o "|" \o trace \o "|" \o phase' \o "|" \o Bit(pending') \o "|"
              \o Bit(queued') \o "|" \o Bit(fence') \o "|" \o journal')

Schedule(refuse) ==
    /\ phase \in {"Ready", "Resume"} /\ (~refuse \/ retries < 2)
    /\ phase' = IF refuse THEN "Rollback" ELSE "Pending"
    /\ pending' = ~refuse /\ queued' = FALSE /\ fence' = ~refuse
    /\ retries' = IF refuse THEN retries + 1 ELSE retries
    /\ UNCHANGED <<completeFaults, failFaults>>
    /\ LET header == IF phase = "Ready" THEN "H" ELSE "R"
           submitted == IF phase = "Ready" THEN "U" ELSE ""
       IN Emit(IF refuse THEN "s" ELSE "S", IF refuse THEN "Full" ELSE "Ok",
               header \o "S", IF refuse THEN header ELSE header \o "S",
               IF refuse THEN submitted ELSE submitted \o "BT")
Idle == /\ phase = "Rollback" /\ phase' = "Resume"
        /\ UNCHANGED <<pending, queued, retries, completeFaults, failFaults, fence>>
        /\ Emit("I", "Ok", "", "", "")
Request(complete) ==
    /\ phase = "Pending" /\ queued' = TRUE
    /\ phase' = IF complete THEN "Complete" ELSE "Fail"
    /\ UNCHANGED <<pending, retries, completeFaults, failFaults, fence>>
    /\ Emit(IF complete THEN "C" ELSE "F", "Ok", "", "", "")
\* F represents ActionFailed and RunFailed. Preflight K last, before
\* committing any of FK. There is no durable F-only intermediate state.
Resolve(rejected) ==
    LET refuse == rejected # "" IN
    /\ phase \in {"Complete", "Fail"}
    /\ queued' = FALSE /\ pending' = refuse /\ fence' = refuse /\ UNCHANGED retries
    /\ LET success == phase = "Complete"
           batch == IF success THEN "C" ELSE "FK"
       IN /\ ~refuse \/ (IF success THEN completeFaults ELSE failFaults) < 2
          /\ completeFaults' = IF refuse /\ success THEN completeFaults + 1 ELSE completeFaults
          /\ failFaults' = IF refuse /\ ~success THEN failFaults + 1 ELSE failFaults
          /\ phase' = IF refuse THEN "Pending" ELSE IF success THEN "Completed" ELSE "Failed"
          /\ ~refuse \/ rejected = SubSeq(batch, Len(batch), Len(batch))
          /\ IF refuse THEN Emit("x", "Full", batch, "", "")
             ELSE IF success THEN Emit("Y", "Ok", "CZ", "CZ", "OCBZ")
             ELSE Emit("Y", "Ok", batch, batch, "AZ")
Service == Idle \/ (\E b \in BOOLEAN : Schedule(b) \/ Request(b))
          \/ (\E row \in {"", "C", "K"} : Resolve(row))
Next == Service \/ (phase \in Terminal /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
TypeOK == /\ retries \in 0..2 /\ completeFaults \in 0..2 /\ failFaults \in 0..2
          /\ phase \in {"Ready", "Rollback", "Resume", "Pending", "Complete", "Fail"} \cup Terminal
          /\ (queued <=> phase \in {"Ready", "Complete", "Fail"})
DispatchSafety == pending <=> phase \in {"Pending", "Complete", "Fail"}
Header == CASE retries = 0 -> "H" [] retries = 1 -> "HR" [] OTHER -> "HRR"
DispatchBeforeCommit == pending => journal = Header \o "S"
TerminalConsistency == /\ (phase = "Completed" => journal = Header \o "SCZ")
                       /\ (phase = "Failed" => journal = Header \o "SFK")
\* A ticket in the journal without its outcome is guarded; a run that ended is forgotten.
FenceGuardsOpenTicket == fence <=> journal = Header \o "S"
RefusalPreservesDurability == [][(Resolve("C") \/ Resolve("K")) => UNCHANGED <<journal, pending, fence>>]_vars
RepeatedRefusalPreservesState == [][Schedule(TRUE) => /\ ~pending' /\ ~queued'
    /\ phase' = "Rollback" /\ journal' = journal \o (IF phase = "Ready" THEN "H" ELSE "R")]_vars
EventuallyResolved == <> (phase \in Terminal)
====
