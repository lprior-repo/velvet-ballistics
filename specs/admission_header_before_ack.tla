---- MODULE admission_header_before_ack ----
EXTENDS Naturals, Sequences, TLC
VARIABLES cut, pc, live, queued, header, ack, rejected
vars == <<cut,pc,live,queued,header,ack,rejected>>
HeaderValue == "ADCO"
Plan == CASE cut = "Full" -> <<"Admit">>
          [] cut = "Normal" -> <<"Admit","Duplicate","Persist","Duplicate">>
          [] OTHER -> <<"Admit",cut,"Persist">>
Init == /\ cut \in {"Full","Normal","BeforeFlush","AfterFlush"}
        /\ pc = 1 /\ live = FALSE /\ queued = 0 /\ header = "-" /\ ack = FALSE /\ rejected = FALSE
Bit(b) == IF b THEN "1" ELSE "0"
Emit(result) == /\ pc' = pc + 1 /\ UNCHANGED cut
                /\ PrintT("VBROW:" \o cut \o "|" \o ToString(pc) \o "|" \o Plan[pc]
                    \o "|" \o result \o "|" \o ToString(queued') \o "|" \o Bit(live')
                    \o "|" \o header' \o "|" \o Bit(ack'))
AdmissionReject == /\ Plan[pc] = "Duplicate" /\ live
                   /\ UNCHANGED <<live,queued,header,ack,rejected>> /\ Emit("Duplicate")
StorageFail == /\ Plan[pc] = "Admit" /\ cut = "Full" /\ rejected' = TRUE
               /\ UNCHANGED <<live,queued,header,ack>> /\ Emit("QueueFull")
EnqueueAdmission == /\ Plan[pc] = "Admit" /\ cut # "Full"
                    /\ live' = TRUE /\ queued' = 4 /\ UNCHANGED <<header,ack,rejected>> /\ Emit("Ok")
FlushFailure == /\ Plan[pc] = "BeforeFlush" /\ queued = 4
                /\ UNCHANGED <<live,queued,header,ack,rejected>> /\ Emit("Unconfirmed")
Flush == /\ queued = 4 /\ header = "-" /\ queued' = 0 /\ header' = HeaderValue
CommitUnconfirmed == /\ Plan[pc] = "AfterFlush" /\ Flush
                     /\ UNCHANGED <<live,ack,rejected>> /\ Emit("Unconfirmed")
PersistHeader == /\ Plan[pc] = "Persist" /\ live /\ ~ack
                 /\ (Flush \/ (header = HeaderValue /\ UNCHANGED <<queued,header>>))
                 /\ ack' = TRUE /\ UNCHANGED <<live,rejected>> /\ Emit("Ok")
Service == /\ pc \in DOMAIN Plan
           /\ (AdmissionReject \/ StorageFail \/ EnqueueAdmission \/ FlushFailure \/ CommitUnconfirmed \/ PersistHeader)
Next == Service \/ (pc > Len(Plan) /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
TypeOK == /\ pc \in 1..(Len(Plan)+1) /\ live \in BOOLEAN /\ queued \in {0,4}
          /\ header \in {"-",HeaderValue} /\ ack \in BOOLEAN /\ rejected \in BOOLEAN
FailurePreventsAck == /\ (rejected => ~ack /\ ~live /\ header = "-")
                      /\ (pc = 3 /\ cut \in {"BeforeFlush","AfterFlush"} => ~ack)
AckRequiresPersistence == ack => live /\ header = HeaderValue /\ queued = 0
LiveStateRequiresAdmission == /\ (live <=> (queued = 4 \/ header = HeaderValue))
                              /\ (queued = 4 => header = "-")
DuplicatePreservesState == pc \in DOMAIN Plan => (Plan[pc] = "Duplicate" => UNCHANGED <<live,queued,header,ack,rejected>>)
DuplicateSafety == [][DuplicatePreservesState]_vars
FailureEventuallyRejected == (cut = "Full") ~> rejected
SuccessEventuallyAcked == (cut # "Full") ~> ack
FiniteProgress == <>(pc > Len(Plan))
====
