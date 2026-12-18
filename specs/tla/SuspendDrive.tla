---- MODULE SuspendDrive ----
EXTENDS Integers, Sequences, TLC

CaseOrder == <<
    "ask_budget_zero", "ask_missing", "ask_success", "ask_timeout_float", "ask_timeout_missing", "ask_timeout_wrong_type", "ask_wrong_type",
    "ask_resume_budget_zero", "ask_resume_missing", "ask_resume_secret_success", "ask_resume_success",
    "do_budget_zero", "do_capability_denied", "do_contract_success", "do_missing_contract", "do_missing_input", "do_secret_input", "do_unknown_contract",
    "error_handler_budget_zero", "error_handler_success",
    "retry_check_body", "retry_check_body_secret", "retry_check_budget_zero", "retry_check_default_body", "retry_check_exhausted", "retry_check_input_overflow", "retry_check_negative", "retry_check_overflow", "retry_check_overflow_budget_zero", "retry_check_wrong_type",
    "wait_event_budget_zero", "wait_event_missing", "wait_event_success", "wait_event_timeout_float", "wait_event_timeout_missing", "wait_event_timeout_wrong_type", "wait_event_wrong_type",
    "wait_until_budget_zero", "wait_until_float", "wait_until_missing", "wait_until_success", "wait_until_wrong_type"
>>
Cases == {CaseOrder[i] : i \in 1..Len(CaseOrder)}

Phases == {"Ready", "Recorded"}
Kinds == {"Do", "WaitUntil", "WaitEvent", "Ask", "AskResume", "RetryCheck", "ErrorHandler"}
Signals == {"Ready", "AwaitingAction", "AwaitingWait", "AwaitingAsk", "StepBudgetExhausted", "Missing0", "Missing1", "timeout", "deadline", "event", "prompt", "number", "Range", "Overflow", "Unknown1", "Unknown2", "Denied", "Taint"}
Statuses == {"Pending", "Running", "Waiting", "Asking", "Succeeded", "Failed"}
SlotValues == {"U", "I64:5", "I64:4", "I64:0", "I64:1", "I64:2", "I64:3", "I64:-1", "I64:65535", "I64:65536", "Bool:true", "F64:1.5"}
Taints == {"-", "Clean", "Secret"}

VARIABLES phase, caseIndex, budget, slot0, taint0, slot1, taint1, slot2, taint2,
          pc, executed, signal, status, effects, ticket
vars == <<phase, caseIndex, budget, slot0, taint0, slot1, taint1, slot2, taint2,
          pc, executed, signal, status, effects, ticket>>

caseId == CaseOrder[caseIndex]
Kind(c) == CASE c \in {"do_budget_zero", "do_capability_denied", "do_contract_success", "do_missing_contract", "do_missing_input", "do_secret_input", "do_unknown_contract"} -> "Do"
              [] c \in {"wait_until_budget_zero", "wait_until_float", "wait_until_missing", "wait_until_success", "wait_until_wrong_type"} -> "WaitUntil"
              [] c \in {"wait_event_budget_zero", "wait_event_missing", "wait_event_success", "wait_event_timeout_float", "wait_event_timeout_missing", "wait_event_timeout_wrong_type", "wait_event_wrong_type"} -> "WaitEvent"
              [] c \in {"ask_budget_zero", "ask_missing", "ask_success", "ask_timeout_float", "ask_timeout_missing", "ask_timeout_wrong_type", "ask_wrong_type"} -> "Ask"
              [] c \in {"ask_resume_budget_zero", "ask_resume_missing", "ask_resume_secret_success", "ask_resume_success"} -> "AskResume"
              [] c \in {"retry_check_body", "retry_check_body_secret", "retry_check_budget_zero", "retry_check_default_body", "retry_check_exhausted", "retry_check_input_overflow", "retry_check_negative", "retry_check_overflow", "retry_check_overflow_budget_zero", "retry_check_wrong_type"} -> "RetryCheck"
              [] OTHER -> "ErrorHandler"
InitialBudget(c) == IF c \in {"do_budget_zero", "wait_until_budget_zero", "wait_event_budget_zero", "ask_budget_zero", "ask_resume_budget_zero", "retry_check_budget_zero", "retry_check_overflow_budget_zero", "error_handler_budget_zero"} THEN 0 ELSE 1
HasTimeout(c) == c \in {"wait_event_success", "wait_event_timeout_float", "wait_event_timeout_missing", "wait_event_timeout_wrong_type", "ask_success", "ask_timeout_float", "ask_timeout_missing", "ask_timeout_wrong_type"}
Slot0(c) == CASE c \in {"ask_success", "ask_timeout_missing", "ask_timeout_wrong_type", "ask_timeout_float", "ask_budget_zero", "ask_resume_budget_zero", "ask_resume_secret_success", "ask_resume_success", "do_budget_zero", "do_capability_denied", "do_contract_success", "do_missing_contract", "do_secret_input", "do_unknown_contract", "wait_event_budget_zero", "wait_event_success", "wait_event_timeout_missing", "wait_event_timeout_wrong_type", "wait_event_timeout_float", "wait_until_budget_zero", "wait_until_success"} -> "I64:5"
                [] c \in {"ask_wrong_type", "retry_check_wrong_type", "wait_event_wrong_type", "wait_until_wrong_type"} -> "Bool:true"
                [] c = "do_missing_input" -> "U"
                [] c = "wait_until_float" -> "F64:1.5"
                [] c \in {"retry_check_body", "retry_check_body_secret"} -> "I64:2"
                [] c = "retry_check_exhausted" -> "I64:3"
                [] c = "retry_check_negative" -> "I64:-1"
                [] c \in {"retry_check_overflow", "retry_check_overflow_budget_zero"} -> "I64:65535"
                [] c = "retry_check_input_overflow" -> "I64:65536"
                [] c \in {"ask_missing", "ask_resume_missing", "retry_check_budget_zero", "retry_check_default_body", "wait_event_missing", "wait_until_missing", "error_handler_success", "error_handler_budget_zero"} -> "U"
                [] OTHER -> "U"
Taint0(c) == IF c \in {"ask_resume_secret_success", "do_secret_input", "retry_check_body_secret"} THEN "Secret"
              ELSE IF Slot0(c) = "U" THEN "-" ELSE "Clean"
Slot1(c) == CASE c \in {"ask_success", "wait_event_success"} -> "I64:4"
                [] c \in {"ask_timeout_wrong_type", "wait_event_timeout_wrong_type"} -> "Bool:true"
                [] c \in {"ask_timeout_float", "wait_event_timeout_float"} -> "F64:1.5"
                [] OTHER -> "U"
Taint1(c) == IF Slot1(c) = "U" THEN "-" ELSE "Clean"
Numeric(v) == v \in {"I64:5", "I64:4", "I64:0", "I64:1", "I64:2", "I64:3", "I64:-1", "I64:65535", "F64:1.5"}
RetryValue(v) == v \in {"I64:0", "I64:1", "I64:2", "I64:3", "I64:4", "I64:5", "I64:65535"}
AttemptOf(v) == CASE v = "U" -> 0 [] v = "I64:0" -> 0 [] v = "I64:1" -> 1 [] v = "I64:2" -> 2 [] v = "I64:3" -> 3 [] v = "I64:4" -> 4 [] v = "I64:5" -> 5 [] v = "I64:65535" -> 65535 [] OTHER -> -1
ActionId(c) == IF c = "do_unknown_contract" THEN 2 ELSE 1
ContractIds(c) == IF c = "do_missing_contract" THEN {0} ELSE {0, 1}
Granted(c) == c # "do_capability_denied"
InputsValid(c) == CASE Kind(c) = "Do" -> Slot0(c) # "U" /\ Taint0(c) = "Clean"
                    [] Kind(c) = "WaitUntil" -> Numeric(Slot0(c))
                    [] Kind(c) = "WaitEvent" -> Numeric(Slot0(c)) /\ (~HasTimeout(c) \/ Numeric(Slot1(c)))
                    [] Kind(c) = "Ask" -> Slot0(c) # "U" /\ Slot0(c) # "Bool:true" /\ (~HasTimeout(c) \/ Numeric(Slot1(c)))
                    [] Kind(c) = "AskResume" -> Slot0(c) # "U"
                    [] Kind(c) = "RetryCheck" -> Slot0(c) = "U" \/ RetryValue(Slot0(c))
                    [] OTHER -> TRUE
Error(c) == ~InputsValid(c)
          \/ (Kind(c) = "Do" /\ ActionId(c) \notin ContractIds(c))
          \/ (Kind(c) = "Do" /\ ActionId(c) = 1 /\ ~Granted(c))
          \/ (Kind(c) = "RetryCheck" /\ Slot0(c) = "I64:65535")
BudgetBlocked(c) == InitialBudget(c) = 0
Target(c) == CASE c \in {"ask_resume_success", "ask_resume_secret_success"} -> 1
                 [] Kind(c) = "RetryCheck" /\ Slot0(c) = "U" -> 1
                 [] Kind(c) = "RetryCheck" /\ AttemptOf(Slot0(c)) < 3 -> 1
                 [] Kind(c) = "RetryCheck" -> 2
                 [] c = "error_handler_success" -> 1
                 [] OTHER -> 0
PostPC(c) == IF BudgetBlocked(c) \/ Error(c) THEN 0 ELSE Target(c)
PostExecuted(c) == IF BudgetBlocked(c) \/ Error(c) \/ Kind(c) = "Do" THEN 0 ELSE 1
PostBudget(c) == IF BudgetBlocked(c) THEN 0 ELSE InitialBudget(c) - 1
Reason(c) == CASE Kind(c) = "Do" /\ ActionId(c) \notin ContractIds(c) -> "Unknown" \o ToString(ActionId(c))
    [] Slot0(c) = "U" -> "Missing0"
    [] HasTimeout(c) /\ Slot1(c) = "U" -> "Missing1"
    [] HasTimeout(c) /\ ~Numeric(Slot1(c)) -> "timeout"
    [] Kind(c) = "WaitUntil" -> "deadline"
    [] Kind(c) = "WaitEvent" -> "event"
    [] Kind(c) = "Ask" -> "prompt"
    [] Kind(c) = "Do" -> IF Taint0(c) = "Secret" THEN "Taint" ELSE "Denied"
    [] Slot0(c) = "Bool:true" -> "number"
    [] Slot0(c) = "I64:65535" -> "Overflow"
    [] OTHER -> "Range"
PostSignal(c) == IF BudgetBlocked(c) THEN "StepBudgetExhausted"
                  ELSE IF Error(c) THEN Reason(c)
                  ELSE CASE Kind(c) = "Do" -> "AwaitingAction"
                            [] Kind(c) \in {"WaitUntil", "WaitEvent"} -> "AwaitingWait"
                            [] Kind(c) = "Ask" -> "AwaitingAsk"
                            [] OTHER -> "StepBudgetExhausted"
PostStatus(c) == IF BudgetBlocked(c) THEN "Pending"
                  ELSE IF Error(c) /\ Kind(c) \in {"Do", "RetryCheck", "ErrorHandler"} THEN "Running"
                  ELSE IF Error(c) THEN "Failed"
                  ELSE CASE Kind(c) = "Do" -> "Running"
                            [] Kind(c) \in {"WaitUntil", "WaitEvent"} -> "Waiting"
                            [] Kind(c) = "Ask" -> "Asking"
                            [] OTHER -> "Succeeded"
PostSlot0(c) == IF BudgetBlocked(c) \/ Error(c) THEN Slot0(c)
                 ELSE IF Kind(c) = "RetryCheck" THEN "I64:" \o ToString(AttemptOf(Slot0(c)) + 1)
                 ELSE Slot0(c)
PostTaint0(c) == IF Kind(c) = "RetryCheck" /\ ~BudgetBlocked(c) /\ ~Error(c) /\ Slot0(c) = "U" THEN "Clean" ELSE Taint0(c)
PostSlot2(c) == IF c \in {"ask_resume_success", "ask_resume_secret_success"} /\ ~BudgetBlocked(c) /\ ~Error(c) THEN Slot0(c) ELSE "U"
PostTaint2(c) == IF c \in {"ask_resume_success", "ask_resume_secret_success"} /\ ~BudgetBlocked(c) /\ ~Error(c) THEN Taint0(c) ELSE "-"
EventValue(v) == IF v = "I64:5" THEN "I64(5)" ELSE v
PostEffects(c) == IF BudgetBlocked(c) THEN "-"
               ELSE IF Error(c) /\ Kind(c) \in {"WaitUntil", "WaitEvent", "Ask", "AskResume"} THEN "StepStarted(0)"
               ELSE IF Kind(c) = "RetryCheck" /\ ~Error(c) THEN "StepStarted(0),StepSucceeded(0,None)"
               ELSE IF Kind(c) = "Do" \/ Error(c) THEN "StepStarted(0)"
               ELSE IF Kind(c) \in {"WaitUntil", "WaitEvent", "Ask"} THEN "StepStarted(0)"
               ELSE IF Kind(c) = "AskResume" THEN "StepStarted(0),SlotWritten(2," \o EventValue(Slot0(c)) \o "," \o Taint0(c) \o "),StepSucceeded(0,Some(2))"
               ELSE "StepStarted(0),StepSucceeded(0,None)"
TicketRun(c) == 1
TicketStep(c) == 0
TicketSequence(c) == 0
TicketAction(c) == ActionId(c)
TicketRunAttempt(c) == 7
TicketAttempt(c) == 1
TicketCapacity(c) == 3
TicketFence(c) == 0
TicketKey == "136998396688267368550594107736999300413"
Ticket(c) == IF Kind(c) = "Do" /\ ~BudgetBlocked(c) /\ ~Error(c) THEN "run=" \o ToString(TicketRun(c)) \o ",step=" \o ToString(TicketStep(c)) \o ",seq=" \o ToString(TicketSequence(c)) \o ",action=" \o ToString(TicketAction(c)) \o ",run_attempt=" \o ToString(TicketRunAttempt(c)) \o ",attempt=" \o ToString(TicketAttempt(c)) \o ",key=" \o TicketKey \o ",capacity=" \o ToString(TicketCapacity(c)) \o ",fence=" \o ToString(TicketFence(c)) ELSE "-"
ExportRow(c) == "VBROW:" \o Kind(c) \o "|" \o c \o "|" \o ToString(budget)
    \o "|" \o ToString(pc) \o "|" \o ToString(executed) \o "|" \o signal' \o "|" \o ToString(pc') \o "|"
    \o ToString(executed') \o "|" \o ToString(budget') \o "|" \o status'
    \o "|" \o slot0 \o "|" \o taint0 \o "|" \o slot1 \o "|" \o taint1
    \o "|" \o slot0' \o "|" \o taint0' \o "|" \o slot2' \o "|" \o taint2'
    \o "|" \o effects' \o "|" \o ticket'

Init == /\ phase = "Ready"
        /\ caseIndex \in 1..Len(CaseOrder)
        /\ budget = InitialBudget(caseId)
        /\ slot0 = Slot0(caseId)
        /\ taint0 = Taint0(caseId)
        /\ slot1 = Slot1(caseId)
        /\ taint1 = Taint1(caseId)
        /\ slot2 = "U"
        /\ taint2 = "-"
        /\ pc = 0
        /\ executed = 0
        /\ signal = "Ready"
        /\ status = "Pending"
        /\ effects = "-"
        /\ ticket = "-"
Evaluate == /\ phase = "Ready"
            /\ phase' = "Recorded"
            /\ budget' = PostBudget(caseId)
            /\ slot0' = PostSlot0(caseId)
            /\ taint0' = PostTaint0(caseId)
            /\ slot1' = Slot1(caseId)
            /\ taint1' = Taint1(caseId)
            /\ slot2' = PostSlot2(caseId)
            /\ taint2' = PostTaint2(caseId)
            /\ pc' = PostPC(caseId)
            /\ executed' = PostExecuted(caseId)
            /\ signal' = PostSignal(caseId)
            /\ status' = PostStatus(caseId)
            /\ effects' = PostEffects(caseId)
            /\ ticket' = Ticket(caseId)
            /\ PrintT(ExportRow(caseId))
            /\ UNCHANGED caseIndex
Next == Evaluate \/ (phase = "Recorded" /\ UNCHANGED vars)
FairSpec == Init /\ [][Next]_vars /\ WF_vars(Evaluate)

InputSnapshot == phase = "Ready" =>
    /\ caseIndex \in 1..Len(CaseOrder)
    /\ budget = InitialBudget(caseId)
    /\ slot0 = Slot0(caseId) /\ taint0 = Taint0(caseId)
    /\ slot1 = Slot1(caseId) /\ taint1 = Taint1(caseId)
RecordedCoherence == phase = "Recorded" =>
    /\ budget = 0
    /\ (status \in {"Asking", "Waiting", "Succeeded"} <=> executed = 1)
    /\ (status = "Waiting" <=> signal = "AwaitingWait")
    /\ (status = "Asking" <=> signal = "AwaitingAsk")
    /\ (status # "Succeeded" => pc = 0 /\ slot0 = Slot0(caseId) /\ taint0 = Taint0(caseId) /\ slot2 = "U")
    /\ slot1 = Slot1(caseId) /\ taint1 = Taint1(caseId)
InputShape == \A c \in Cases :
    (Kind(c) = "Do" => (c = "do_contract_success" => Ticket(c) # "-"))
    /\ (Kind(c) = "RetryCheck" /\ ~BudgetBlocked(c) /\ ~Error(c) =>
        PostPC(c) = IF AttemptOf(Slot0(c)) < 3 THEN 1 ELSE 2)
NoEarlyEffects == \A c \in Cases : BudgetBlocked(c) => PostEffects(c) = "-"
TicketConcrete == phase = "Recorded" => ((ticket # "-") <=> signal = "AwaitingAction")
TypeOK == /\ phase \in Phases
          /\ caseIndex \in 1..Len(CaseOrder)
          /\ budget \in {0, 1}
          /\ slot0 \in SlotValues /\ slot1 \in SlotValues /\ slot2 \in SlotValues
          /\ taint0 \in Taints /\ taint1 \in Taints /\ taint2 \in Taints
          /\ pc \in {0, 1, 2}
          /\ executed \in {0, 1}
          /\ signal \in Signals
          /\ status \in Statuses
          /\ effects \in STRING
          /\ ticket \in STRING
Progress == <> (phase = "Recorded")
====
