---- MODULE LaneRearm ----
\* A concurrent for_each lane in the drive loop. Steps: 1 is the body step that may
\* fail, 2 is its handler (inside the lane), 3 is the lane end. Items run one after
\* another through the same lane. At lane end every step is decided by the
\* kernel LaneRearm(state, handled): Succeeded and handled-Failed steps re-arm to
\* Pending, an unhandled Failed step refuses, anything else is kept. The body step
\* that is Succeeded is kept as it is (the drive loop's body exception).
EXTENDS Naturals, TLC, Sequences

CONSTANT Items

VARIABLES count, cur, pc, st, mode, runFailed, unhandledSeen

vars == <<count, cur, pc, st, mode, runFailed, unhandledSeen>>

Steps == {1, 2, 3}
States == {"Pending", "Running", "Succeeded", "Failed"}
Modes == {"ok", "handled", "unhandled"}
Pcs == {1, 2, 3, 4, 5}

Handled == st[2] = "Succeeded"

Init == /\ count \in 1..Items
        /\ mode \in [1..Items -> Modes]
        /\ cur = 1
        /\ pc = 1
        /\ st = [s \in Steps |-> "Pending"]
        /\ runFailed = FALSE
        /\ unhandledSeen = FALSE

\* Body entry: a Succeeded body is re-armed on entry, then marked Running.
Enter == /\ pc = 1
         /\ ~runFailed
         /\ st[1] \in {"Pending", "Succeeded"}
         /\ st' = [st EXCEPT ![1] = "Running"]
         /\ UNCHANGED <<count, cur, pc, mode, runFailed, unhandledSeen>>

\* Body entry from Failed is refused by the frame transition table: the run fails.
Refused == /\ pc = 1
           /\ ~runFailed
           /\ st[1] = "Failed"
           /\ runFailed' = TRUE
           /\ pc' = 5
           /\ UNCHANGED <<count, cur, st, mode, unhandledSeen>>

\* The body step runs for the current item and follows the item's mode.
Finish == /\ pc = 1
          /\ ~runFailed
          /\ st[1] = "Running"
          /\ \/ /\ mode[cur] = "ok"
                /\ st' = [st EXCEPT ![1] = "Succeeded"]
                /\ pc' = 3
                /\ UNCHANGED <<runFailed, unhandledSeen>>
             \/ /\ mode[cur] = "handled"
                /\ st' = [st EXCEPT ![1] = "Failed"]
                /\ pc' = 2
                /\ UNCHANGED <<runFailed, unhandledSeen>>
             \/ /\ mode[cur] = "unhandled"
                /\ st' = [st EXCEPT ![1] = "Failed"]
                /\ runFailed' = TRUE
                /\ unhandledSeen' = TRUE
                /\ pc' = 5
          /\ UNCHANGED <<count, cur, mode>>

\* The handler recovers the failure inside the lane.
Handler == /\ pc = 2
           /\ ~runFailed
           /\ st[1] = "Failed"
           /\ st' = [st EXCEPT ![2] = "Succeeded"]
           /\ pc' = 3
           /\ UNCHANGED <<count, cur, mode, runFailed, unhandledSeen>>

\* Kernel decision for one step at lane end: Pending, Keep or Refuse.
Decide(s, st3) ==
    IF st3[s] = "Succeeded" \/ (st3[s] = "Failed" /\ st3[2] = "Succeeded") THEN "Pending"
    ELSE IF st3[s] = "Failed" THEN "Refuse"
    ELSE "Keep"

\* The shell does not call the kernel for a Succeeded body step, it keeps it.
Consulted(s, st3) == ~(s = 1 /\ st3[s] = "Succeeded")

\* Replay rows: one per kernel call, with the state, handled flag and decision.
Emit(s, st3) ==
    IF Consulted(s, st3)
    THEN PrintT("VBROW:" \o st3[s] \o "|" \o (IF st3[2] = "Succeeded" THEN "T" ELSE "F")
                \o "|" \o Decide(s, st3))
    ELSE TRUE

LaneEnd == /\ pc = 3
           /\ ~runFailed
           /\ LET st3 == [st EXCEPT ![3] = "Succeeded"]
                  refuse == \E s \in Steps: Decide(s, st3) = "Refuse"
                  rearmed == [s \in Steps |->
                                 IF Decide(s, st3) = "Pending" /\ Consulted(s, st3)
                                 THEN "Pending"
                                 ELSE st3[s]]
              IN /\ Emit(1, st3) /\ Emit(2, st3) /\ Emit(3, st3)
                 /\ IF refuse
                    THEN /\ st' = st3
                         /\ runFailed' = TRUE
                         /\ unhandledSeen' = unhandledSeen
                         /\ pc' = 5
                         /\ cur' = cur
                    ELSE /\ st' = rearmed
                         /\ runFailed' = FALSE
                         /\ unhandledSeen' = unhandledSeen
                         /\ IF cur < count
                            THEN /\ cur' = cur + 1
                                 /\ pc' = 1
                            ELSE /\ cur' = cur
                                 /\ pc' = 4
           /\ UNCHANGED <<count, mode>>

Terminal == /\ pc \in {4, 5}
            /\ UNCHANGED vars

Next == Enter \/ Refused \/ Finish \/ Handler \/ LaneEnd \/ Terminal

Spec == Init /\ [][Next]_vars
             /\ WF_vars(Enter) /\ WF_vars(Finish) /\ WF_vars(Handler) /\ WF_vars(LaneEnd)

TypeOK == /\ count \in 1..Items
          /\ cur \in 1..count
          /\ pc \in Pcs
          /\ st \in [Steps -> States]
          /\ mode \in [1..Items -> Modes]
          /\ runFailed \in BOOLEAN
          /\ unhandledSeen \in BOOLEAN

\* A re-armed lane has no Failed or Running step when the next item starts.
RearmedLaneClean == (pc = 1 /\ cur > 1) => \A s \in Steps: st[s] \in {"Pending", "Succeeded", "Running"} /\ (st[s] = "Running" => s = 1)

\* A run fails only if a failure was unhandled.
RunFailsOnlyUnhandled == runFailed => unhandledSeen

Progress == <>(pc \in {4, 5})

====
