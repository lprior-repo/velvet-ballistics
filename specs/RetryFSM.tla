
---- MODULE RetryFSM ----

EXTENDS Integers, Sequences, TLC

MAX_U16 == 65535

CONSTANT RunId, StepId, MaxAttemptsValue

ASSUME MaxAttemptsValue \in 1..MAX_U16

VARIABLES
    runs,
    actionAttempts,
    framePC,
    stepState,
    retrySteps,
    last_error

Runs == RunId
Steps == StepId
MaxAttempts == MaxAttemptsValue

StepStates == {"Pending", "Running", "Failed"}
FailureTypes == {"Retryable", "NonRetryable"}
ErrorKinds == {"None", "NonRetryableFailure", "RetryExhausted"}

FailureOutcome(run, step, failureType) ==
    CASE failureType = "NonRetryable" \/ step \notin retrySteps ->
        [state |-> "Failed", attempts |-> actionAttempts[run][step], pc |-> framePC[run], error |-> "NonRetryableFailure"]
      [] actionAttempts[run][step] + 1 < MaxAttempts ->
        [state |-> "Running", attempts |-> actionAttempts[run][step] + 1, pc |-> step, error |-> "None"]
      [] OTHER ->
        [state |-> "Failed", attempts |-> actionAttempts[run][step] + 1, pc |-> framePC[run], error |-> "RetryExhausted"]

Capacity(step) == ToString(IF step \in retrySteps THEN MaxAttempts ELSE 1)

ReplayKey(run, step, operation) ==
    "VBROW:" \o Capacity(1) \o "|" \o Capacity(2) \o "|"
        \o ToString(run) \o "|" \o ToString(step) \o "|"
        \o ToString(actionAttempts[run][step] + 1) \o "|" \o operation \o "|"

FailureRow(run, step, failureType, outcome) ==
    LET retry == outcome.state = "Running"
        ticket == IF retry THEN outcome.attempts + 1 ELSE actionAttempts[run][step] + 1
    IN PrintT(ReplayKey(run, step, failureType)
        \o ToString(outcome.pc) \o "|" \o ToString(ticket) \o "|"
        \o (IF retry THEN "Resumable|0|ActionFailed,StepStarted,ActionScheduledTicket|ActionFailed,StepStarted,ActionScheduled"
            ELSE "Absent|1|ActionFailed,RunFailed,RetryCheckpoint|ActionFailed,RunFailed"))

StaleRefusalRow(run, step) ==
    PrintT(ReplayKey(run, step, "StaleCompletion")
        \o ToString(framePC[run]) \o "|" \o ToString(actionAttempts[run][step] + 1)
        \o "|Resumable|0|None|None")

Init ==
    /\ runs = {}
    /\ actionAttempts = [run \in Runs |-> [step \in Steps |-> 0]]
    /\ framePC = [run \in Runs |-> 1]
    /\ stepState = [run \in Runs |-> [step \in Steps |-> "Pending"]]
    /\ retrySteps \in SUBSET Steps
    /\ last_error = [run \in Runs |-> [step \in Steps |-> "None"]]


AddRun(run) ==
    /\ run \notin runs
    /\ runs' = runs \cup {run}
    /\ actionAttempts' = [actionAttempts EXCEPT ![run] = [step \in Steps |-> 0]]
    /\ stepState' = [stepState EXCEPT ![run] = [step \in Steps |-> "Pending"]]
    /\ framePC' = [framePC EXCEPT ![run] = 1]
    /\ last_error' = [last_error EXCEPT ![run] = [step \in Steps |-> "None"]]
    /\ UNCHANGED <<retrySteps>>


StartStep(run, step) ==
    /\ run \in runs
    /\ stepState[run][step] = "Pending"
    /\ \A other \in Steps : stepState[run][other] # "Running"
    /\ stepState' = [stepState EXCEPT ![run][step] = "Running"]
    /\ framePC' = [framePC EXCEPT ![run] = step]
    /\ last_error' = [last_error EXCEPT ![run][step] = "None"]
    /\ UNCHANGED <<runs, actionAttempts, retrySteps>>


ActionFailed(run, step, failureType) ==
    /\ run \in runs
    /\ stepState[run][step] = "Running"
    /\ actionAttempts[run][step] < MaxAttempts
    /\ LET outcome == FailureOutcome(run, step, failureType) IN
        /\ FailureRow(run, step, failureType, outcome)
        /\ stepState' = [stepState EXCEPT ![run][step] = outcome.state]
        /\ actionAttempts' = [actionAttempts EXCEPT ![run][step] = outcome.attempts]
        /\ framePC' = [framePC EXCEPT ![run] = outcome.pc]
        /\ last_error' = [last_error EXCEPT ![run][step] = outcome.error]
    /\ UNCHANGED <<runs, retrySteps>>


StaleCompletionRejected(run, step) ==
    /\ stepState[run][step] = "Running"
    /\ actionAttempts[run][step] > 0
    /\ StaleRefusalRow(run, step)
    /\ actionAttempts' = actionAttempts
    /\ framePC' = framePC
    /\ stepState' = stepState
    /\ UNCHANGED <<runs, retrySteps, last_error>>

TerminalStutter ==
    /\ runs = Runs
    /\ \A run \in Runs, step \in Steps : stepState[run][step] # "Running"
    /\ UNCHANGED <<runs, actionAttempts, framePC, stepState, retrySteps, last_error>>





Next ==
    \E run \in Runs, step \in Steps, ftype \in FailureTypes :
        \/ AddRun(run)
        \/ StartStep(run, step)
        \/ ActionFailed(run, step, ftype)
        \/ StaleCompletionRejected(run, step)
        \/ TerminalStutter

vars == <<runs, actionAttempts, framePC, stepState, retrySteps, last_error>>

ActionFailedRetryable(run, step) == ActionFailed(run, step, "Retryable")





Fairness ==
    \A run \in Runs, step \in Steps : WF_vars(ActionFailedRetryable(run, step))


Spec == Init /\ [][Next]_vars /\ Fairness

TypeOK ==
    /\ runs \in SUBSET Runs
    /\ actionAttempts \in [Runs -> [Steps -> 0..MAX_U16]]
    /\ framePC \in [Runs -> Steps]
    /\ stepState \in [Runs -> [Steps -> StepStates]]
    /\ retrySteps \subseteq Steps
    /\ last_error \in [Runs -> [Steps -> ErrorKinds]]
    /\ \A run \in Runs, step \in Steps : actionAttempts[run][step] <= MaxAttempts





NoImplicitRetry ==
    \A run \in Runs, step \in Steps \ retrySteps : actionAttempts[run][step] = 0

NoDoubleRetryAfterExhaustion ==
    \A run \in Runs, step \in Steps :
        actionAttempts[run][step] >= MaxAttempts
            => stepState[run][step] = "Failed"

RetryExhaustionIsTyped ==
    \A run \in Runs, step \in Steps :
        actionAttempts[run][step] >= MaxAttempts
            => last_error[run][step] = "RetryExhausted"

NoSilentSaturation ==
    \A run \in Runs, step \in Steps :
        stepState[run][step] = "Running"
            => actionAttempts[run][step] < MaxAttempts






FramePCResetOnRetry ==
    \A run \in Runs :
        run \in runs /\ (\E step \in Steps : stepState[run][step] = "Running") /\ framePC[run] \in Steps
            => stepState[run][framePC[run]] = "Running"


EventuallyTerminalOrExhausted ==
    \A run \in Runs, step \in Steps :
        (run \in runs /\ stepState[run][step] = "Running") ~> stepState[run][step] = "Failed"

THEOREM Spec => []NoDoubleRetryAfterExhaustion
THEOREM Spec => []RetryExhaustionIsTyped
THEOREM Spec => []NoSilentSaturation
THEOREM Spec => []FramePCResetOnRetry


THEOREM Spec => EventuallyTerminalOrExhausted

====
