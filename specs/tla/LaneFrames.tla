---- MODULE LaneFrames ----
EXTENDS Naturals, Sequences, TLC

\* The parent sets slot `before`, two lanes set `first` and `second`, the join puts its
\* results into `output`, then the parent sets `after`. Lanes run one after another in the
\* frame of the parent, and the group keeps its progress in `output`.
CONSTANTS Slots

VARIABLES before, first, second, output, after, pc, frame, own
plan == <<before, first, second, output, after>>
vars == <<plan, pc, frame, own>>

Accepted == {first, second} \cap {before, output, after} = {}

Row == PrintT("VBROW:" \o ToString(before) \o "|" \o ToString(first) \o "|"
              \o ToString(second) \o "|" \o ToString(output) \o "|" \o ToString(after)
              \o "|" \o (IF Accepted THEN "Accepted" ELSE "Refused"))

\* `frame` is the one frame of the run. `own` is what the parent has if lanes get a copy.
Init == /\ before \in Slots /\ first \in Slots /\ second \in Slots
        /\ output \in Slots /\ after \in Slots
        /\ pc = "Check"
        /\ frame = [s \in Slots |-> "unset"] /\ own = frame

Check == /\ pc = "Check" /\ Row
         /\ pc' = IF Accepted THEN "Before" ELSE "Refused"
         /\ UNCHANGED <<plan, frame, own>>
Before == /\ pc = "Before" /\ pc' = "Start"
          /\ frame' = [frame EXCEPT ![before] = "parent"]
          /\ own' = [own EXCEPT ![before] = "parent"]
          /\ UNCHANGED plan
Start == /\ pc = "Start" /\ pc' = "First"
         /\ frame' = [frame EXCEPT ![output] = "none done"]
         /\ own' = [own EXCEPT ![output] = "none done"]
         /\ UNCHANGED plan
First == /\ pc = "First" /\ pc' = "FirstEnd"
         /\ frame' = [frame EXCEPT ![first] = "lane"]
         /\ UNCHANGED <<plan, own>>
FirstEnd == /\ pc = "FirstEnd" /\ pc' = "Second"
            /\ frame' = [frame EXCEPT ![output] =
                           IF @ = "none done" THEN "one done" ELSE "lost"]
            /\ own' = [own EXCEPT ![output] = "one done"]
            /\ UNCHANGED plan
Second == /\ pc = "Second" /\ pc' = "SecondEnd"
          /\ frame' = [frame EXCEPT ![second] = "lane"]
          /\ UNCHANGED <<plan, own>>
SecondEnd == /\ pc = "SecondEnd" /\ pc' = "Joined"
             /\ frame' = [frame EXCEPT ![output] =
                            IF @ = "one done" THEN "both done" ELSE "lost"]
             /\ own' = [own EXCEPT ![output] = "both done"]
             /\ UNCHANGED plan
After == /\ pc = "Joined" /\ pc' = "Finished"
         /\ frame' = [frame EXCEPT ![after] = "parent again"]
         /\ own' = [own EXCEPT ![after] = "parent again"]
         /\ UNCHANGED plan
Over == pc \in {"Refused", "Finished"} /\ UNCHANGED vars
Next == Check \/ Before \/ Start \/ First \/ FirstEnd \/ Second \/ SecondEnd \/ After \/ Over
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

TypeOK == /\ plan \in Slots \X Slots \X Slots \X Slots \X Slots
          /\ DOMAIN frame = Slots /\ DOMAIN own = Slots
\* Slot flow promises the parent the slots that it assigned itself, with its own values.
LanesDoNotReachTheParent == \A s \in Slots : own[s] # "unset" => frame[s] = own[s]
\* A plan in which each scope has its own slots is not refused.
SeparateSlotsAreAccepted ==
    pc = "Refused" => \E lane \in {first, second} : lane \in {before, output, after}
Ends == <>(pc \in {"Refused", "Finished"})
====
