---- MODULE HandlerRearm ----
EXTENDS Integers, Sequences, TLC

Steps == 0..5
BodyStates == <<"Pending", "Succeeded", "Failed", "Running",
                "Skipped", "Waiting", "Asking", "Cancelled">>
LastCase == 8 + Len(BodyStates)
Cases == 1..LastCase
Body == 1
Control == 4
NoHandler == -1
StepStates == {BodyStates[i] : i \in DOMAIN BodyStates}

VARIABLES caseId, phase, pc, states, handlers, outcome, error,
          slotValue, slotTaint, beforePc, beforeStates, beforeSlotValue, beforeSlotTaint
vars == <<caseId, phase, pc, states, handlers, outcome, error,
          slotValue, slotTaint, beforePc, beforeStates, beforeSlotValue, beforeSlotTaint>>

CaseName(c) == CASE c = 1 -> "SucceededBeforeSharedFailures"
                 [] c = 2 -> "ChainedHandlers"
                 [] c = 3 -> "PCMismatch"
                 [] c = 4 -> "ControlNotSucceeded"
                 [] c = 5 -> "StartNotSucceeded"
                 [] c = 6 -> "ForeignHandler"
                 [] c = 7 -> "HandlerPending"
                 [] c = 8 -> "HandlerAndControlPending"
                 [] OTHER -> "Body" \o BodyStates[c - 8]

InitialPC(c) == IF c = 3 THEN 2 ELSE Body
InitialStates(c) ==
    [i \in Steps |->
        CASE c = 1 ->
                 CASE i = 0 -> "Succeeded"
                   [] i = 1 -> "Succeeded"
                   [] i \in {2, 3} -> "Failed"
                   [] i = 4 -> "Succeeded"
                   [] OTHER -> "Pending"
          [] c = 2 ->
                 CASE i = 0 -> "Succeeded"
                   [] i = 1 -> "Failed"
                   [] i = 2 -> "Failed"
                   [] i \in {3, 4} -> "Succeeded"
                   [] OTHER -> "Pending"
          [] c = 3 ->
                 CASE i = 0 -> "Succeeded"
                   [] i = 1 -> "Failed"
                   [] i = 3 -> "Succeeded"
                   [] i = 4 -> "Succeeded"
                   [] OTHER -> "Pending"
          [] c \in {4, 7, 8} ->
                 CASE i = 0 -> "Succeeded"
                   [] i = 1 -> "Failed"
                   [] c = 4 /\ i = 3 -> "Succeeded"
                   [] c = 7 /\ i = 4 -> "Succeeded"
                   [] OTHER -> "Pending"
          [] c = 5 ->
                 CASE i = 0 -> "Pending"
                   [] i = 1 -> "Failed"
                   [] i \in {3, 4} -> "Succeeded"
                   [] OTHER -> "Pending"
          [] c > 8 ->
                 CASE i \in {0, 3, 4} -> "Succeeded"
                   [] i = 1 -> "Failed"
                   [] i = 2 -> BodyStates[c - 8]
                   [] OTHER -> "Pending"
          [] OTHER ->
                 CASE i \in {0, 3, 4, 5} -> "Succeeded"
                   [] i = 1 -> "Failed"
                   [] OTHER -> "Pending"]
InitialHandlers(c) ==
    [i \in Steps |->
        IF c = 1 /\ i \in {2, 3} THEN 4
        ELSE IF c = 2 /\ i = 1 THEN 2
        ELSE IF c = 2 /\ i = 2 THEN 3
        ELSE IF (c \in {3, 4, 5, 7, 8} \/ c > 8) /\ i = 1 THEN 3
        ELSE IF c = 6 /\ i = 1 THEN 5
        ELSE NoHandler]

RECURSIVE HandlerWitness(_, _, _)
HandlerWitness(failed, stateMap, handlerMap) ==
    IF stateMap[0] # "Succeeded" \/ failed >= Control THEN FALSE
    ELSE LET handler == handlerMap[failed]
         IN IF handler = NoHandler \/ handler <= failed \/ handler > Control
            THEN FALSE
            ELSE IF stateMap[handler] = "Succeeded" THEN TRUE
                 ELSE IF stateMap[handler] = "Failed"
                      THEN HandlerWitness(handler, stateMap, handlerMap)
                      ELSE FALSE

CanRearm(pcValue, stateMap, handlerMap) ==
    /\ pcValue = Body
    /\ stateMap[Control] = "Succeeded"
    /\ \A step \in Body..Control :
           IF stateMap[step] = "Failed"
           THEN HandlerWitness(step, stateMap, handlerMap)
           ELSE stateMap[step] \in {"Pending", "Succeeded"}

ExpectedError(pcValue, stateMap) ==
    IF pcValue # Body \/ stateMap[Control] # "Succeeded"
    THEN "loop rearm requires successful owned backedge"
    ELSE "loop body step not in rearmable state"

ResetStates(stateMap) ==
    [i \in Steps |->
        IF i \in Body..Control /\ stateMap[i] = "Succeeded"
        THEN "Pending"
        ELSE IF i \in Body..(Control - 1) /\ stateMap[i] = "Failed"
             THEN "Pending" ELSE stateMap[i]]

StateCode(s) == CASE s = "Pending" -> "P"
                    [] s = "Succeeded" -> "S"
                    [] s = "Failed" -> "F"
                    [] s = "Running" -> "R"
                    [] s = "Skipped" -> "K"
                    [] s = "Waiting" -> "W"
                    [] s = "Asking" -> "A"
                    [] s = "Cancelled" -> "C"
RECURSIVE FrameCode(_, _)
FrameCode(i, stateMap) ==
    IF i > 5 THEN "" ELSE StateCode(stateMap[i]) \o FrameCode(i + 1, stateMap)

ExportRow(c, initialPc, initialStates, result, reason, nextPc, nextStates,
          nextValue, nextTaint) ==
    "VBROW:" \o CaseName(c) \o "|" \o ToString(initialPc) \o "|"
    \o FrameCode(0, initialStates) \o "|" \o result \o "|" \o reason \o "|"
    \o ToString(nextPc) \o "|" \o FrameCode(0, nextStates) \o "|"
    \o nextValue \o "|" \o nextTaint

Init ==
    /\ caseId = 1
    /\ phase = "Ready"
    /\ pc = InitialPC(1)
    /\ states = InitialStates(1)
    /\ handlers = InitialHandlers(1)
    /\ outcome = "Waiting"
    /\ error = "-"
    /\ slotValue = "99"
    /\ slotTaint = "Secret"
    /\ beforePc = InitialPC(1)
    /\ beforeStates = InitialStates(1)
    /\ beforeSlotValue = "99"
    /\ beforeSlotTaint = "Secret"

Evaluate ==
    LET accepted == CanRearm(pc, states, handlers)
        reason == IF accepted THEN "-" ELSE ExpectedError(pc, states)
        result == IF accepted THEN "Success" ELSE "Refusal"
        nextStates == IF accepted THEN ResetStates(states) ELSE states
    IN /\ phase = "Ready"
       /\ phase' = "Recorded"
       /\ outcome' = result
       /\ error' = reason
       /\ states' = nextStates
       /\ pc' = pc
       /\ slotValue' = slotValue
       /\ slotTaint' = slotTaint
       /\ UNCHANGED <<caseId, handlers, beforePc, beforeStates,
                       beforeSlotValue, beforeSlotTaint>>
       /\ PrintT(ExportRow(caseId, beforePc, beforeStates, result, reason,
                           pc', states', slotValue', slotTaint'))

LoadNext ==
    /\ phase = "Recorded"
    /\ caseId < LastCase
    /\ caseId' = caseId + 1
    /\ phase' = "Ready"
    /\ pc' = InitialPC(caseId + 1)
    /\ states' = InitialStates(caseId + 1)
    /\ handlers' = InitialHandlers(caseId + 1)
    /\ outcome' = "Waiting"
    /\ error' = "-"
    /\ slotValue' = "99"
    /\ slotTaint' = "Secret"
    /\ beforePc' = InitialPC(caseId + 1)
    /\ beforeStates' = InitialStates(caseId + 1)
    /\ beforeSlotValue' = "99"
    /\ beforeSlotTaint' = "Secret"

FinishCases ==
    /\ phase = "Recorded"
    /\ caseId = LastCase
    /\ phase' = "Done"
    /\ UNCHANGED <<caseId, pc, states, handlers, outcome, error,
                    slotValue, slotTaint, beforePc, beforeStates,
                    beforeSlotValue, beforeSlotTaint>>
Finish == /\ phase = "Done" /\ UNCHANGED vars
Next == Evaluate \/ LoadNext \/ FinishCases \/ Finish
FairSpec == Init /\ [][Next]_vars /\ WF_vars(Evaluate) /\ WF_vars(LoadNext)
          /\ WF_vars(FinishCases)

TypeOK ==
    /\ caseId \in Cases
    /\ phase \in {"Ready", "Recorded", "Done"}
    /\ pc \in Steps
    /\ states \in [Steps -> StepStates]
    /\ handlers \in [Steps -> ({NoHandler} \cup Steps)]
    /\ outcome \in {"Waiting", "Success", "Refusal"}
    /\ error \in {"-", "loop rearm requires successful owned backedge",
                     "loop body step not in rearmable state"}
    /\ slotValue \in {"99"}
    /\ slotTaint \in {"Secret"}
    /\ beforePc \in Steps
    /\ beforeStates \in [Steps -> StepStates]
    /\ beforeSlotValue \in {"99"}
    /\ beforeSlotTaint \in {"Secret"}

InputSnapshot ==
    phase \in {"Ready", "Recorded"} =>
        /\ beforePc = InitialPC(caseId)
        /\ beforeStates = InitialStates(caseId)
        /\ handlers = InitialHandlers(caseId)
        /\ beforeSlotValue = "99"
        /\ beforeSlotTaint = "Secret"

DecisionCorrectness ==
    phase = "Recorded" =>
        /\ outcome = IF CanRearm(beforePc, beforeStates, handlers)
                       THEN "Success" ELSE "Refusal"
        /\ error = IF CanRearm(beforePc, beforeStates, handlers)
                    THEN "-" ELSE ExpectedError(beforePc, beforeStates)

(* A failure is handled when it sits in a set of failed steps that is closed under
   "goes to its handler": every member's handler lies later in the loop region and
   has either succeeded or is a member itself. Handlers only point forward, so such
   a set always ends in a handler that succeeded. *)
FailureHandled(step) ==
    \E chain \in SUBSET (Body..Control) :
        /\ step \in chain
        /\ \A s \in chain :
              /\ beforeStates[s] = "Failed"
              /\ handlers[s] \in (s + 1)..Control
              /\ beforeStates[handlers[s]] = "Succeeded" \/ handlers[s] \in chain
LoopSettled ==
    /\ beforePc = Body
    /\ beforeStates[Control] = "Succeeded"
    /\ \A s \in Body..Control : beforeStates[s] \in {"Pending", "Succeeded", "Failed"}
    /\ \A s \in Body..Control :
          beforeStates[s] = "Failed" => beforeStates[0] = "Succeeded" /\ FailureHandled(s)
RearmOnlyASettledLoop ==
    phase = "Recorded" =>
        /\ (outcome = "Success") <=> LoopSettled
        /\ outcome = "Success" =>
              /\ \A s \in Body..Control : states[s] = "Pending"
              /\ \A s \in Steps \ (Body..Control) : states[s] = beforeStates[s]

(* Scope and entry checks are stated without calling CanRearm: a foreign
   handler or a different program counter must never authorize a rearm. *)
HandlerScopeRespected ==
    phase = "Recorded" /\ outcome = "Success" =>
        /\ \A s \in Body..Control :
              beforeStates[s] = "Failed" => handlers[s] \in (s + 1)..Control

RearmNeedsLoopEntryPC ==
    phase = "Recorded" /\ outcome = "Success" => beforePc = Body

RefusalAtomicity ==
    phase = "Recorded" /\ outcome = "Refusal" =>
        /\ pc = beforePc
        /\ states = beforeStates
        /\ slotValue = beforeSlotValue
        /\ slotTaint = beforeSlotTaint
        /\ error = ExpectedError(beforePc, beforeStates)

SuccessExactness ==
    phase = "Recorded" /\ outcome = "Success" =>
        /\ pc = beforePc
        /\ states = ResetStates(beforeStates)
        /\ slotValue = beforeSlotValue
        /\ slotTaint = beforeSlotTaint
        /\ error = "-"

Progress == <> (phase = "Done")
====
