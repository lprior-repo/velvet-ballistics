---- MODULE HandlerEntry ----
EXTENDS Naturals, Sequences, TLC

(* A failure goes to the handler of its step. The engine finds a failure of its
   own, a worker reports a failed action. The plan holds one parallel block with
   two lanes, 0, 1 { 2 .. 6 }, 7, 8: its start is step 1 and its join step 6. The
   failed step stands in the block or before it, the handler in the block or
   behind it. A run that leaves the block gives its lanes back. The row of a
   failed action is durable before its handler runs, and a crash can come in
   between. *)

VARIABLES cause, failed, handler, named, phase, pc, step, slot, lanes, charge, row, live
frame == <<pc, step, slot, lanes, charge>>
vars == <<cause, failed, handler, named, phase, frame, row, live>>

Lanes == 2
InBlock(s) == 1 < s /\ s <= 6

Init == /\ cause \in {"engine", "action"} /\ failed \in {0, 3} /\ handler \in {5, 8}
        /\ named \in BOOLEAN /\ (InBlock(handler) => InBlock(failed))
        /\ phase = "failing" /\ pc = failed /\ slot = "-" /\ row = "-" /\ live = <<>>
        /\ step = (IF cause = "engine" THEN "Failed" ELSE "Running")
        /\ lanes = (IF InBlock(failed) THEN Lanes ELSE 0) /\ charge = 0

(* A failed action is not charged; a step that the engine failed is. *)
Enter == /\ phase = "failing" /\ phase' = "handling"
         /\ pc' = handler /\ step' = "Failed"
         /\ slot' = (IF named THEN ToString(failed) ELSE "-")
         /\ lanes' = (IF InBlock(failed) /\ ~InBlock(handler) THEN lanes - Lanes ELSE lanes)
         /\ charge' = (IF cause = "engine" THEN 1 ELSE 0)
         /\ row' = (IF cause = "action" THEN "ActionFailed" ELSE "StepFailed")
         /\ live' = frame'
         /\ UNCHANGED <<cause, failed, handler, named>>
         /\ PrintT("VBROW:enter|" \o cause \o "|" \o ToString(failed) \o "|" \o ToString(handler) \o "|"
                   \o (IF named THEN "slot" ELSE "none") \o "|" \o ToString(lanes) \o "|" \o ToString(pc') \o "|"
                   \o step' \o "|" \o slot' \o "|" \o ToString(lanes') \o "|" \o ToString(charge'))
(* The frame is gone and everything in it is read back from the rows. For an action
   that is its failure alone. The engine writes its own failure in the same batch as
   what follows it, so the handler has begun in that case. *)
Crash == /\ phase = "handling" /\ phase' = "down"
         /\ pc' = failed /\ step' = "Running" /\ slot' = "-" /\ lanes' = 0 /\ charge' = 0
         /\ UNCHANGED <<cause, failed, handler, named, row, live>>
Recover == /\ phase = "down" /\ phase' = "handling"
           /\ pc' = (IF row \in {"ActionFailed", "StepFailed"} THEN handler ELSE failed)
           /\ step' = "Failed" /\ slot' = (IF named THEN ToString(failed) ELSE "-")
           /\ lanes' = (IF InBlock(pc') THEN Lanes ELSE 0)
           /\ charge' = (IF row = "StepFailed" THEN 1 ELSE 0)
           /\ UNCHANGED <<cause, failed, handler, named, row, live>>
           /\ PrintT("VBROW:recover|" \o cause \o "|" \o ToString(failed) \o "|" \o ToString(handler) \o "|"
                     \o (IF named THEN "slot" ELSE "none") \o "|" \o ToString(pc') \o "|"
                     \o step' \o "|" \o slot' \o "|" \o ToString(lanes') \o "|" \o ToString(charge'))
Next == Enter \/ Crash \/ Recover \/ (phase = "handling" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Enter) /\ WF_vars(Recover)

TypeOK == /\ phase \in {"failing", "handling", "down"} /\ pc \in 0..8
          /\ step \in {"Running", "Failed"} /\ lanes \in 0..Lanes /\ charge \in 0..1

(* Lanes are held exactly while the run stands in the block, wherever it came from. *)
LanesMatchThePlace == phase # "down" => (lanes > 0 <=> InBlock(pc))
(* The handler sees which step failed, if the plan has a place for that. *)
HandlerKnowsTheFailure == phase = "handling" => /\ step = "Failed" /\ pc = handler
                                                /\ (named <=> slot = ToString(failed))
(* A restart puts the run where it stood, not merely somewhere legal. *)
RestartChangesNothing == phase = "handling" => frame = live
HandlerRuns == []<>(phase = "handling")
====
