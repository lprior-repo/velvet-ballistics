---- MODULE ClientAdmission ----
EXTENDS Naturals, Sequences, TLC

(* One admit_client call after accept. Unlike ConnectionLifecycle (normal
   service), registration can fail. Wait is a defensive call: accept_pending
   normally stops before taking this socket. Full tables project to the one
   old victim and the newcomer. Counters represent deltas below saturation.
   Terminal self-loop, safety only, no fairness or symmetry. *)
VARIABLES room, fault, done, inserted, displaced, rejected, error, advanced
vars == <<room, fault, done, inserted, displaced, rejected, error, advanced>>
Rooms == {"Free", "Displace", "Wait"}
Faults == {"Ok", "Overflow", "Poll"}
Init == /\ room \in Rooms /\ fault \in Faults
        /\ room = "Wait" => fault = "Ok"
        /\ done = FALSE /\ inserted = 0 /\ displaced = 0 /\ rejected = 0
        /\ error = "None" /\ advanced = 0

RejectClient(reason) == /\ rejected' = 1 /\ error' = reason /\ inserted' = 0
Admit == /\ inserted' = 1 /\ UNCHANGED <<rejected, error>>
Step == /\ done = FALSE /\ done' = TRUE /\ UNCHANGED <<room, fault>>
        /\ displaced' = IF room = "Displace" THEN 1 ELSE 0
        /\ advanced' = IF room = "Wait" \/ fault = "Overflow" THEN 0 ELSE 1
        /\ IF room = "Wait" \/ fault = "Overflow" THEN RejectClient("Limit")
           ELSE IF fault = "Poll" THEN RejectClient("Poll") ELSE Admit
        /\ PrintT("VBROW:" \o room \o "|" \o fault \o "|" \o ToString(inserted')
                  \o "|" \o ToString(displaced') \o "|" \o ToString(rejected')
                  \o "|" \o error' \o "|" \o ToString(advanced'))
Next == Step \/ (done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ room \in Rooms /\ fault \in Faults /\ done \in BOOLEAN
          /\ {inserted, displaced, rejected, advanced} \subseteq 0..1
          /\ error \in {"None", "Limit", "Poll"}
RejectionRecorded == done =>
    /\ rejected + inserted = 1
    /\ error = (IF inserted = 1 THEN "None" ELSE IF fault = "Poll" THEN "Poll" ELSE "Limit")
Placement == done => /\ (inserted = 1) = (room # "Wait" /\ fault = "Ok")
                     /\ (displaced = 1) = (room = "Displace")
TokenOrder == done => (advanced = 1) = (inserted = 1 \/ fault = "Poll")
====
