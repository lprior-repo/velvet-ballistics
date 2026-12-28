---- MODULE RecoveryFrameHydration ----
EXTENDS Integers, FiniteSets, Sequences, TLC

CONSTANTS MaxStepCount, MaxSlotCount, MaxPendingActionCount, MaxSlotValue

StepStates == {"Pending", "Running", "Succeeded", "Failed", "Skipped", "Waiting", "Asking", "Cancelled"}
RecoveredStepStates == {"Running", "Succeeded", "Failed", "Waiting", "Asking"}
TaintValues == {"Clean", "DerivedFromSecret", "Secret", "Random", "TimeDependent"}
SlotValues == 0..MaxSlotValue
Cases == {"running", "succeeded", "failed", "pc-selection", "tainted-slot", "overwrite-slot",
          "missing-slot", "invalid-slot", "legacy-extra", "corrupt-taint", "waiting", "asking",
          "pending-action", "completed-action", "zero-steps"}
StepEventKinds == {"Started", "Succeeded", "Failed", "Waiting", "Asking"}
ActionEventKinds == {"ActionScheduled", "ActionCompleted"}
SlotEventKinds == {"SlotWrite", "MissingSlot", "InvalidSlotValue", "LegacyExtra", "CorruptTaint"}
MaxEventCount == 3
Max(a,b) == IF a >= b THEN a ELSE b
Min(a,b) == IF a <= b THEN a ELSE b
MaxSet(s) == CHOOSE x \in s : \A y \in s : x >= y
MinSet(s) == CHOOSE x \in s : \A y \in s : x <= y

StepEvent(kind, step) == [kind |-> kind, step |-> step, slot |-> 0, value |-> 0, taint |-> "Clean"]
SlotEvent(kind, slot, value, taint) == [kind |-> kind, step |-> 0, slot |-> slot, value |-> value, taint |-> taint]
History(c) ==
    CASE c = "running" -> <<StepEvent("Started", 0)>>
      [] c = "succeeded" -> <<StepEvent("Started", 0), StepEvent("Succeeded", 0)>>
      [] c = "failed" -> <<StepEvent("Started", 0), StepEvent("Failed", 0)>>
      [] c = "pc-selection" -> <<StepEvent("Started", 2), StepEvent("Started", 1), StepEvent("Succeeded", 1)>>
      [] c = "tainted-slot" -> <<StepEvent("Started", 0), SlotEvent("SlotWrite", 1, 1, "Secret")>>
      [] c = "overwrite-slot" -> <<StepEvent("Started", 0), SlotEvent("SlotWrite", 0, 0, "Clean"), SlotEvent("SlotWrite", 0, 1, "Secret")>>
      [] c = "missing-slot" -> <<StepEvent("Started", 0), SlotEvent("MissingSlot", 0, 0, "Clean")>>
      [] c = "invalid-slot" -> <<StepEvent("Started", 0), SlotEvent("InvalidSlotValue", 0, MaxSlotValue + 1, "Clean")>>
      [] c = "legacy-extra" -> <<StepEvent("Started", 0), SlotEvent("LegacyExtra", 1, 1, "Secret")>>
      [] c = "corrupt-taint" -> <<StepEvent("Started", 0), SlotEvent("CorruptTaint", 0, 1, "Clean")>>
      [] c = "waiting" -> <<StepEvent("Started", 0), StepEvent("Waiting", 0)>>
      [] c = "asking" -> <<StepEvent("Started", 0), StepEvent("Asking", 0)>>
      [] c = "pending-action" -> <<StepEvent("Started", 0), StepEvent("ActionScheduled", 0)>>
      [] c = "completed-action" -> <<StepEvent("Started", 0), StepEvent("ActionScheduled", 0), StepEvent("ActionCompleted", 0)>>
      [] c = "zero-steps" -> <<SlotEvent("SlotWrite", 0, 1, "Clean")>>

InitSteps == [i \in 0..(MaxStepCount - 1) |-> [present |-> FALSE, step |-> i, state |-> "Pending"]]
InitSlots == [i \in 0..(MaxSlotCount - 1) |-> [present |-> FALSE, slot |-> i, value |-> 0, taint |-> "Clean"]]
InitUnsupported == [slot_values |-> FALSE, slot_taint |-> FALSE, action_payloads |-> FALSE, pending_actions |-> FALSE]
InitSeed == [step_count |-> 0, slot_count |-> 0, first_step |-> 0, pc |-> 0, steps |-> InitSteps,
             slots |-> InitSlots, pending_action_count |-> 0, unsupported |-> InitUnsupported]
InitFrame == [available |-> FALSE, run_id |-> 0, step_count |-> 0, slot_count |-> 0, pc |-> 0,
              executed |-> 0, parallel |-> 0, max_parallel |-> 0, written |-> 0,
              step_states |-> [i \in 0..(MaxStepCount - 1) |-> "Pending"], slots |-> InitSlots]

VARIABLES case_id, index, journal, seed, seed_error, tail_error, hydration, hydration_error,
          tail_hydration, frame, steps_started, steps_succeeded,
          actions_scheduled, actions_resolved, suspensions, slots_written
vars == <<case_id, index, journal, seed, seed_error, tail_error, hydration, hydration_error,
          tail_hydration, frame, steps_started, steps_succeeded,
          actions_scheduled, actions_resolved, suspensions, slots_written>>
StepEntrySet == {seed.steps[i] : i \in DOMAIN seed.steps}
SlotEntrySet == {seed.slots[i] : i \in DOMAIN seed.slots}
TailStepIndices(es) == {i \in 1..Len(es) : es[i].kind \in (StepEventKinds \cup ActionEventKinds)}
TailSlotIndices(es) == {i \in 1..Len(es) : es[i].kind \in SlotEventKinds}
TailStepCount(es) == IF TailStepIndices(es) = {} THEN 0 ELSE MaxSet({es[i].step : i \in TailStepIndices(es)}) + 1
TailFirstStep(es) == IF TailStepIndices(es) = {} THEN 0 ELSE MinSet({es[i].step : i \in TailStepIndices(es)})
TailSlotCount(es) == IF TailSlotIndices(es) = {} THEN 0 ELSE MaxSet({es[i].slot : i \in TailSlotIndices(es)}) + 1
TailExecuted(es) == Cardinality({i \in 1..Len(es) : es[i].kind \in (StepEventKinds \cup SlotEventKinds \cup ActionEventKinds)})
TailParallel(es) == Cardinality({i \in 1..Len(es) : es[i].kind = "ActionScheduled"}) - Cardinality({i \in 1..Len(es) : es[i].kind = "ActionCompleted"})
RECURSIVE TailStepReplay(_, _, _)
TailStepReplay(es, i, states) ==
    IF i > Len(es) THEN states ELSE
    LET e == es[i]
        updated == IF e.kind = "Started" THEN [states EXCEPT ![e.step] = "Running"]
                  ELSE IF e.kind = "Succeeded" THEN [states EXCEPT ![e.step] = "Succeeded"]
                  ELSE IF e.kind = "Failed" THEN [states EXCEPT ![e.step] = "Failed"]
                  ELSE IF e.kind = "Waiting" THEN [states EXCEPT ![e.step] = "Waiting"]
                  ELSE IF e.kind = "Asking" THEN [states EXCEPT ![e.step] = "Asking"] ELSE states
    IN TailStepReplay(es, i + 1, updated)
RECURSIVE TailSlotReplay(_, _, _)
TailSlotReplay(es, i, slots) ==
    IF i > Len(es) THEN slots ELSE
    LET e == es[i]
        old == slots[e.slot]
        taint == IF e.kind = "LegacyExtra" THEN IF old.present THEN old.taint ELSE "Secret" ELSE e.taint
        updated == IF e.kind \in {"SlotWrite", "LegacyExtra"}
                   THEN [slots EXCEPT ![e.slot] = [present |-> TRUE, slot |-> e.slot, value |-> e.value, taint |-> taint]]
                   ELSE slots
    IN TailSlotReplay(es, i + 1, updated)
RECURSIVE SeqCode(_, _)
SeqCode(values, i) == IF i > Len(values) THEN "" ELSE (IF i = 1 THEN "" ELSE ",") \o values[i] \o SeqCode(values, i + 1)

SeedTypeInvariant ==
    /\ seed.step_count \in 0..MaxStepCount /\ seed.slot_count \in 0..MaxSlotCount
    /\ seed.pc \in 0..(MaxStepCount - 1) /\ seed.first_step \in 0..(MaxStepCount - 1)
    /\ DOMAIN seed.steps = 0..(MaxStepCount - 1)
    /\ \A i \in DOMAIN seed.steps : seed.steps[i].step = i /\ seed.steps[i].state \in StepStates
         /\ seed.steps[i].present \in BOOLEAN
         /\ (seed.steps[i].present => seed.steps[i].state \in RecoveredStepStates)
    /\ DOMAIN seed.slots = 0..(MaxSlotCount - 1)
    /\ \A i \in DOMAIN seed.slots : seed.slots[i].slot = i /\ seed.slots[i].present \in BOOLEAN
         /\ seed.slots[i].value \in SlotValues /\ seed.slots[i].taint \in TaintValues
    /\ seed.pending_action_count \in 0..MaxPendingActionCount
    /\ seed.unsupported.slot_values \in BOOLEAN /\ seed.unsupported.slot_taint \in BOOLEAN
    /\ seed.unsupported.action_payloads \in BOOLEAN /\ seed.unsupported.pending_actions \in BOOLEAN
    /\ steps_started \in 0..MaxEventCount /\ steps_succeeded \in 0..MaxEventCount
    /\ actions_scheduled \in 0..MaxEventCount /\ actions_resolved \in 0..MaxEventCount
    /\ suspensions \in 0..MaxEventCount /\ slots_written \in 0..MaxEventCount
FrameTypeInvariant ==
    /\ frame.available \in BOOLEAN /\ frame.run_id \in {0, 1}
    /\ frame.step_count \in 0..MaxStepCount /\ frame.slot_count \in 0..MaxSlotCount
    /\ frame.pc \in 0..(MaxStepCount - 1) /\ frame.executed \in 0..MaxEventCount
    /\ frame.parallel \in 0..MaxEventCount /\ frame.max_parallel \in 0..MaxEventCount
    /\ frame.written \in 0..MaxSlotCount /\ DOMAIN frame.step_states = 0..(MaxStepCount - 1)
    /\ \A i \in DOMAIN frame.step_states : frame.step_states[i] \in StepStates
    /\ DOMAIN frame.slots = 0..(MaxSlotCount - 1)
    /\ \A i \in DOMAIN frame.slots : frame.slots[i].present \in BOOLEAN
         /\ frame.slots[i].value \in SlotValues /\ frame.slots[i].taint \in TaintValues
    /\ (frame.available => frame.run_id = 1 /\ frame.pc < frame.step_count)
TypeInvariant ==
    /\ case_id \in Cases /\ index \in 0..Len(History(case_id)) /\ Len(journal) = index
    /\ journal = SubSeq(History(case_id), 1, index)
    /\ seed_error \in {"None", "CorruptSlotTaint"}
    /\ tail_error \in {"None", "Unsupported:slot_values", "Unsupported:pending_timers", "Unsupported:pending_asks", "ReplayDivergence:slot_value", "CorruptSlotTaint"}
    /\ hydration \in {"Pending", "Err"}
    /\ hydration_error \in {"None", "slot_values", "slot_taint", "action_payloads", "pending_actions", "pending_timers", "pending_asks", "workflow_missing", "ReplayDivergence:zero_steps", "CorruptSlotTaint"}
    /\ tail_hydration \in {"Pending", "Ok", "Err"}
    /\ SeedTypeInvariant /\ FrameTypeInvariant
DuplicateFreeSteps == \A i,j \in DOMAIN seed.steps : i # j /\ seed.steps[i].present /\ seed.steps[j].present => seed.steps[i].step # seed.steps[j].step
DuplicateFreeSlots == \A i,j \in DOMAIN seed.slots : i # j /\ seed.slots[i].present /\ seed.slots[j].present => seed.slots[i].slot # seed.slots[j].slot
UnsupportedStateRejected == (seed.unsupported.slot_values \/ seed.unsupported.slot_taint \/ seed.unsupported.action_payloads \/ seed.unsupported.pending_actions \/ seed.pending_action_count > 0 \/ tail_error \in {"Unsupported:pending_timers", "Unsupported:pending_asks"}) => hydration = "Err"
PendingActionsRejected == seed.pending_action_count > 0 => hydration_error = "pending_actions" /\ tail_hydration = "Err"
PcValidAfterHydration == frame.available => frame.pc < frame.step_count
PcOutOfBoundsMeansErr == index = 0 \/ tail_hydration = "Err" \/ seed.pc < seed.step_count
PcObserved == tail_hydration = "Ok" => seed.steps[frame.pc].present /\ frame.step_states[frame.pc] # "Pending"
StepStateValid == \A e \in StepEntrySet : e.present => e.state \in RecoveredStepStates
SlotValueValid == \A e \in SlotEntrySet : e.present => e.value \in SlotValues /\ e.taint \in TaintValues /\ e.slot \in 0..(MaxSlotCount - 1)
StepStateMatch == tail_hydration = "Ok" => \A e \in StepEntrySet : e.present => frame.step_states[e.step] = e.state
UnmentionedStepsPending == tail_hydration = "Ok" => \A i \in 0..(seed.step_count - 1) : ~seed.steps[i].present => frame.step_states[i] = "Pending"
SuspensionRejected == \A e \in StepEntrySet : e.present /\ e.state \in {"Waiting", "Asking"} =>
    /\ tail_hydration = "Err"
    /\ hydration_error = IF e.state = "Waiting" THEN "pending_timers" ELSE "pending_asks"
SeedPcTracksHighestObserved == \A i \in DOMAIN seed.steps : seed.steps[i].present => seed.pc >= i
SeedAndTailStatesAgree == tail_hydration = "Ok" => \A i \in 0..(seed.step_count - 1) : frame.step_states[i] = IF seed.steps[i].present THEN seed.steps[i].state ELSE "Pending"
SeedAndTailSlotsAgree == tail_hydration = "Ok" => \A i \in 0..(seed.slot_count - 1) : frame.slots[i] = seed.slots[i]
RawSeedHydrationIsRefused == hydration = "Err" => hydration_error # "None"
TailRejectsUnreconstructableState ==
    (tail_error # "None" \/ seed.pending_action_count > 0 \/ TailParallel(journal) # 0)
        => tail_hydration = "Err"
\* A slot whose only writes carry no taint may hold a secret, so it is restored as one.
UntaintedWritesOnly(slot) ==
    /\ \E i \in DOMAIN journal : journal[i].kind = "LegacyExtra" /\ journal[i].slot = slot
    /\ ~\E i \in DOMAIN journal : journal[i].kind = "SlotWrite" /\ journal[i].slot = slot
UnknownTaintIsSecret ==
    \A slot \in 0..(MaxSlotCount - 1) : UntaintedWritesOnly(slot) =>
        /\ seed.slots[slot].present /\ seed.slots[slot].taint = "Secret"
        /\ tail_hydration = "Ok" => frame.slots[slot].taint = "Secret"
TailPcUsesFirstObserved == tail_hydration = "Ok" => frame.pc = TailFirstStep(journal)
FrameDimensionsMatchJournal == tail_hydration = "Ok" => frame.step_count = TailStepCount(journal) /\ frame.slot_count = TailSlotCount(journal)
FrameAccountingMatchesJournal == tail_hydration = "Ok" => frame.executed = TailExecuted(journal) /\ frame.parallel = TailParallel(journal) /\ frame.max_parallel = 0 /\ frame.written = Cardinality({i \in DOMAIN seed.slots : seed.slots[i].present})
TailStateReplayMatchesJournal == tail_hydration = "Ok" => frame.step_states = TailStepReplay(journal, 1, [i \in 0..(MaxStepCount - 1) |-> "Pending"]) /\ frame.slots = TailSlotReplay(journal, 1, InitSlots)

StepStateName(s) == IF s = "Pending" THEN "Pending" ELSE IF s = "Running" THEN "Running" ELSE IF s = "Succeeded" THEN "Succeeded" ELSE IF s = "Failed" THEN "Failed" ELSE IF s = "Waiting" THEN "Waiting" ELSE IF s = "Asking" THEN "Asking" ELSE "Pending"
ValueCode(v) == "I64:" \o ToString(7 + v)
CellCode(c) == IF c.present THEN ValueCode(c.value) \o "@" \o c.taint ELSE "E@Clean"
StatesCode(ss, count) == SeqCode([i \in 1..count |-> IF ss[i - 1].present THEN StepStateName(ss[i - 1].state) ELSE "Pending"], 1)
SlotsCode(ss, count) == SeqCode([i \in 1..count |-> CellCode(ss[i - 1])], 1)
FrameStatesCode(ff, count) == SeqCode([i \in 1..count |-> ff.step_states[i - 1]], 1)
EventCode(e) ==
    IF e.kind = "Started" THEN "S" \o ToString(e.step)
    ELSE IF e.kind = "Succeeded" THEN "Y" \o ToString(e.step)
    ELSE IF e.kind = "Failed" THEN "F" \o ToString(e.step)
    ELSE IF e.kind = "Waiting" THEN "W" \o ToString(e.step)
    ELSE IF e.kind = "Asking" THEN "A" \o ToString(e.step)
    ELSE IF e.kind = "ActionScheduled" THEN "X" \o ToString(e.step)
    ELSE IF e.kind = "ActionCompleted" THEN "D" \o ToString(e.step)
    ELSE IF e.kind = "SlotWrite" THEN "V" \o ToString(e.slot) \o "=" \o ToString(e.value) \o "=" \o e.taint
    ELSE IF e.kind = "MissingSlot" THEN "M" \o ToString(e.slot)
    ELSE IF e.kind = "InvalidSlotValue" THEN "B" \o ToString(e.slot)
    ELSE IF e.kind = "LegacyExtra" THEN "L" \o ToString(e.slot) \o "=" \o ToString(e.value)
    ELSE "C" \o ToString(e.slot) \o "=" \o ToString(e.value)
RECURSIVE JournalCode(_, _)
JournalCode(es, i) == IF i > Len(es) THEN "" ELSE (IF i = 1 THEN "" ELSE ",") \o EventCode(es[i]) \o JournalCode(es, i + 1)
UnsupportedCode(u) == (IF u.slot_values THEN "1" ELSE "0") \o (IF u.slot_taint THEN "1" ELSE "0") \o (IF u.action_payloads THEN "1" ELSE "0") \o (IF u.pending_actions THEN "1" ELSE "0")
SeedFieldCode(error_code, sd, field) == IF error_code = "None" THEN ToString(sd[field]) ELSE "-"
SeedStatesCode(error_code, sd) == IF error_code = "None" THEN StatesCode(sd.steps, sd.step_count) ELSE "-"
SeedSlotsCode(error_code, sd) == IF error_code = "None" THEN SlotsCode(sd.slots, sd.slot_count) ELSE "-"
RawHydrationCode(error_code, sd) ==
    IF error_code # "None" THEN error_code
    ELSE IF sd.step_count = 0 THEN "ReplayDivergence:zero_steps"
    ELSE IF sd.unsupported.slot_values THEN "slot_values"
    ELSE IF sd.unsupported.slot_taint THEN "slot_taint"
    ELSE IF sd.unsupported.action_payloads THEN "action_payloads"
    ELSE IF sd.pending_action_count > 0 THEN "pending_actions"
    ELSE IF \E i \in DOMAIN sd.steps : sd.steps[i].present /\ sd.steps[i].state = "Waiting" THEN "pending_timers"
    ELSE IF \E i \in DOMAIN sd.steps : sd.steps[i].present /\ sd.steps[i].state = "Asking" THEN "pending_asks"
    ELSE "workflow_missing"
TailErrorCode(ec) == IF ec = "Unsupported:slot_values" THEN "slot_values" ELSE IF ec = "Unsupported:pending_timers" THEN "pending_timers" ELSE IF ec = "Unsupported:pending_asks" THEN "pending_asks" ELSE IF ec = "ReplayDivergence:slot_value" THEN "slot_value" ELSE IF ec = "CorruptSlotTaint" THEN "CorruptSlotTaint" ELSE ec
TailHydrationCode(ec, sd, es) ==
    IF TailStepCount(es) = 0 THEN "zero_steps"
    ELSE IF ec # "None" THEN TailErrorCode(ec)
    ELSE IF sd.pending_action_count > 0 \/ TailParallel(es) # 0 THEN "pending_actions"
    ELSE IF \E i \in DOMAIN es : es[i].kind = "ActionScheduled" THEN "parallel"
    ELSE "Ok"

Init ==
    /\ case_id \in Cases /\ index = 0 /\ journal = <<>> /\ seed = InitSeed
    /\ seed_error = "None" /\ tail_error = "None" /\ hydration = "Pending" /\ hydration_error = "None"
    /\ tail_hydration = "Pending" /\ frame = InitFrame
    /\ steps_started = 0 /\ steps_succeeded = 0 /\ actions_scheduled = 0 /\ actions_resolved = 0 /\ suspensions = 0 /\ slots_written = 0

ConsumeEvent ==
    /\ index < Len(History(case_id))
    /\ LET event == History(case_id)[index + 1]
           is_state_event == event.kind \in StepEventKinds
           is_action_schedule == event.kind = "ActionScheduled"
           is_action_complete == event.kind = "ActionCompleted"
           is_slot == event.kind \in SlotEventKinds
           state == IF event.kind = "Started" THEN "Running" ELSE IF event.kind = "Succeeded" THEN "Succeeded" ELSE IF event.kind = "Failed" THEN "Failed" ELSE IF event.kind = "Waiting" THEN "Waiting" ELSE IF event.kind = "Asking" THEN "Asking" ELSE "Pending"
           next_steps == IF is_state_event THEN [seed.steps EXCEPT ![event.step] = [present |-> TRUE, step |-> event.step, state |-> state]] ELSE seed.steps
           valid_slot == event.kind \in {"SlotWrite", "LegacyExtra"}
           previous_slot == seed.slots[event.slot]
           next_taint == IF event.kind = "LegacyExtra" THEN IF previous_slot.present THEN previous_slot.taint ELSE "Secret" ELSE event.taint
           next_slots == IF valid_slot THEN [seed.slots EXCEPT ![event.slot] = [present |-> TRUE, slot |-> event.slot, value |-> event.value, taint |-> next_taint]] ELSE seed.slots
           next_step_count == IF is_state_event THEN Max(seed.step_count, event.step + 1) ELSE seed.step_count
           next_slot_count == IF is_slot THEN Max(seed.slot_count, event.slot + 1) ELSE seed.slot_count
           has_step == \E i \in DOMAIN seed.steps : seed.steps[i].present
           first_step == IF is_state_event THEN IF has_step THEN Min(seed.first_step, event.step) ELSE event.step ELSE seed.first_step
           next_pending == seed.pending_action_count + IF is_action_schedule THEN 1 ELSE IF is_action_complete THEN -1 ELSE 0
           next_events == Append(journal, event)
           next_seed == [seed EXCEPT !.step_count = next_step_count, !.slot_count = next_slot_count, !.first_step = first_step,
               !.pc = IF is_state_event THEN Max(seed.pc, event.step) ELSE seed.pc,
               !.steps = next_steps, !.slots = next_slots, !.pending_action_count = next_pending,
               !.unsupported.slot_values = seed.unsupported.slot_values \/ event.kind \in {"MissingSlot", "InvalidSlotValue"}
                   \/ (event.kind = "Succeeded" /\ ~(\E i \in DOMAIN next_slots : next_slots[i].present)),
               !.unsupported.slot_taint = seed.unsupported.slot_taint \/ event.kind = "LegacyExtra",
               !.unsupported.pending_actions = next_pending > 0]
           next_seed_error == IF event.kind = "CorruptTaint" THEN "CorruptSlotTaint" ELSE seed_error
           next_tail_error == IF tail_error # "None" THEN tail_error ELSE IF event.kind = "Waiting" THEN "Unsupported:pending_timers" ELSE IF event.kind = "Asking" THEN "Unsupported:pending_asks" ELSE IF event.kind = "MissingSlot" THEN "Unsupported:slot_values" ELSE IF event.kind = "InvalidSlotValue" THEN "ReplayDivergence:slot_value" ELSE IF event.kind = "CorruptTaint" THEN "CorruptSlotTaint" ELSE "None"
           next_raw == RawHydrationCode(next_seed_error, next_seed)
           next_tail == TailHydrationCode(next_tail_error, next_seed, next_events)
           next_tail_steps == TailStepReplay(next_events, 1, [i \in 0..(MaxStepCount - 1) |-> "Pending"])
           next_tail_slots == TailSlotReplay(next_events, 1, InitSlots)
           next_frame == IF next_tail = "Ok" THEN [available |-> TRUE, run_id |-> 1,
               step_count |-> TailStepCount(next_events), slot_count |-> TailSlotCount(next_events), pc |-> TailFirstStep(next_events),
               executed |-> TailExecuted(next_events), parallel |-> TailParallel(next_events), max_parallel |-> 0,
               written |-> Cardinality({i \in DOMAIN next_seed.slots : next_seed.slots[i].present}),
               step_states |-> next_tail_steps, slots |-> next_tail_slots] ELSE InitFrame
       IN
       /\ journal' = next_events /\ index' = index + 1 /\ seed' = next_seed /\ seed_error' = next_seed_error /\ tail_error' = next_tail_error
       /\ hydration' = "Err" /\ hydration_error' = next_raw /\ tail_hydration' = IF next_tail = "Ok" THEN "Ok" ELSE "Err"
       /\ frame' = next_frame
       /\ steps_started' = steps_started + IF event.kind = "Started" THEN 1 ELSE 0
       /\ steps_succeeded' = steps_succeeded + IF event.kind = "Succeeded" THEN 1 ELSE 0
       /\ actions_scheduled' = actions_scheduled + IF is_action_schedule THEN 1 ELSE 0
       /\ actions_resolved' = actions_resolved + IF is_action_complete THEN 1 ELSE 0
       /\ suspensions' = suspensions + IF event.kind \in {"Waiting", "Asking"} THEN 1 ELSE 0
       /\ slots_written' = slots_written + IF is_slot THEN 1 ELSE 0
       /\ UNCHANGED case_id
       /\ PrintT("VBROW:" \o case_id \o "|" \o ToString(index + 1) \o "|" \o JournalCode(next_events, 1) \o "|"
          \o (IF next_seed_error = "None" THEN "Ok" ELSE next_seed_error) \o "|"
          \o SeedFieldCode(next_seed_error, next_seed, "step_count") \o "|" \o SeedFieldCode(next_seed_error, next_seed, "slot_count") \o "|"
          \o SeedFieldCode(next_seed_error, next_seed, "first_step") \o "|" \o SeedFieldCode(next_seed_error, next_seed, "pc") \o "|"
          \o SeedStatesCode(next_seed_error, next_seed) \o "|" \o SeedSlotsCode(next_seed_error, next_seed) \o "|"
          \o (IF next_seed_error = "None" THEN UnsupportedCode(next_seed.unsupported) ELSE "-") \o "|"
          \o ToString(steps_started + IF event.kind = "Started" THEN 1 ELSE 0) \o "|"
          \o ToString(steps_succeeded + IF event.kind = "Succeeded" THEN 1 ELSE 0) \o "|"
          \o ToString(actions_scheduled + IF is_action_schedule THEN 1 ELSE 0) \o "|" \o ToString(actions_resolved + IF is_action_complete THEN 1 ELSE 0) \o "|"
          \o ToString(suspensions + IF event.kind \in {"Waiting", "Asking"} THEN 1 ELSE 0) \o "|" \o ToString(slots_written + IF is_slot THEN 1 ELSE 0) \o "|"
          \o "Err" \o "|" \o next_raw \o "|" \o (IF next_tail = "Ok" THEN "Ok" ELSE "Err") \o "|"
          \o (IF next_tail = "Ok" THEN "-" ELSE next_tail) \o "|" \o (IF next_tail = "Ok" THEN "1" ELSE "-") \o "|"
          \o (IF next_tail = "Ok" THEN ToString(next_frame.step_count) ELSE "-") \o "|" \o (IF next_tail = "Ok" THEN ToString(next_frame.slot_count) ELSE "-") \o "|"
          \o (IF next_tail = "Ok" THEN ToString(next_frame.pc) ELSE "-") \o "|" \o (IF next_tail = "Ok" THEN ToString(next_frame.executed) ELSE "-") \o "|"
          \o (IF next_tail = "Ok" THEN ToString(next_frame.parallel) ELSE "-") \o "|" \o (IF next_tail = "Ok" THEN ToString(next_frame.max_parallel) ELSE "-") \o "|"
          \o (IF next_tail = "Ok" THEN ToString(next_frame.written) ELSE "-") \o "|"
          \o (IF next_tail = "Ok" THEN FrameStatesCode(next_frame, next_frame.step_count) ELSE "-") \o "|"
          \o (IF next_tail = "Ok" THEN SlotsCode(next_frame.slots, next_frame.slot_count) ELSE "-"))

Next == ConsumeEvent \/ (index = Len(History(case_id)) /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(ConsumeEvent)
EventualHistoryCompletion == <> (index = Len(History(case_id)))
THEOREM Spec => []SeedTypeInvariant
THEOREM Spec => []FrameTypeInvariant
THEOREM Spec => []TypeInvariant
THEOREM Spec => []DuplicateFreeSteps
THEOREM Spec => []DuplicateFreeSlots
THEOREM Spec => []UnsupportedStateRejected
THEOREM Spec => []PendingActionsRejected
THEOREM Spec => []PcValidAfterHydration
THEOREM Spec => []PcOutOfBoundsMeansErr
THEOREM Spec => []PcObserved
THEOREM Spec => []StepStateValid
THEOREM Spec => []SlotValueValid
THEOREM Spec => []StepStateMatch
THEOREM Spec => []UnmentionedStepsPending
THEOREM Spec => []SuspensionRejected
THEOREM Spec => []SeedPcTracksHighestObserved
THEOREM Spec => []SeedAndTailStatesAgree
THEOREM Spec => []SeedAndTailSlotsAgree
THEOREM Spec => []RawSeedHydrationIsRefused
THEOREM Spec => []TailRejectsUnreconstructableState
THEOREM Spec => []TailPcUsesFirstObserved
THEOREM Spec => []FrameDimensionsMatchJournal
THEOREM Spec => []FrameAccountingMatchesJournal
THEOREM Spec => []TailStateReplayMatchesJournal
THEOREM Spec => EventualHistoryCompletion

====
