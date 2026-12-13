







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
    maxAttempts,
    retryPolicy,
    stepHasRetryCheck,
    last_error

Runs == RunId
Steps == StepId
MaxAttempts == MaxAttemptsValue
StepStates == {"Pending", "Running", "Failed"}
RetryPolicies == {"Retryable", "NonRetryable"}
FailureTypes == {"Retryable", "NonRetryable"}
ErrorKinds == {"None", "NonRetryableFailure", "RetryExhausted"}





FailureOutcome(run, step, failureType) ==
    CASE failureType = "NonRetryable" \/ ~stepHasRetryCheck[run][step] ->
        [state |-> "Failed", attempts |-> actionAttempts[run][step], pc |-> framePC[run], error |-> "NonRetryableFailure"]
      [] actionAttempts[run][step] + 1 < maxAttempts[run][step] ->
        [state |-> "Running", attempts |-> actionAttempts[run][step] + 1, pc |-> step, error |-> "None"]
      [] OTHER ->
        [state |-> "Failed", attempts |-> actionAttempts[run][step] + 1, pc |-> framePC[run], error |-> "RetryExhausted"]


Init ==
    /\ runs = {}
    /\ actionAttempts = [run \in Runs |-> [step \in Steps |-> 0]]
    /\ framePC = [run \in Runs |-> 1]
    /\ stepState = [run \in Runs |-> [step \in Steps |-> "Pending"]]
    /\ maxAttempts = [run \in Runs |-> [step \in Steps |-> MaxAttempts]]
    /\ retryPolicy = [run \in Runs |-> [step \in Steps |-> "Retryable"]]
    /\ stepHasRetryCheck = [run \in Runs |-> [step \in Steps |-> TRUE]]
    /\ last_error = [run \in Runs |-> [step \in Steps |-> "None"]]


AddRun(run) ==
    /\ run \notin runs
    /\ runs' = runs \cup {run}
    /\ actionAttempts' = [actionAttempts EXCEPT ![run] = [step \in Steps |-> 0]]
    /\ stepState' = [stepState EXCEPT ![run] = [step \in Steps |-> "Pending"]]
    /\ framePC' = [framePC EXCEPT ![run] = 1]
    /\ last_error' = [last_error EXCEPT ![run] = [step \in Steps |-> "None"]]
    /\ UNCHANGED <<maxAttempts, retryPolicy, stepHasRetryCheck>>


StartStep(run, step) ==
    /\ run \in runs
    /\ stepState[run][step] = "Pending"
    /\ \A other \in Steps : stepState[run][other] # "Running"
    /\ stepState' = [stepState EXCEPT ![run][step] = "Running"]
    /\ framePC' = [framePC EXCEPT ![run] = step]
    /\ last_error' = [last_error EXCEPT ![run][step] = "None"]
    /\ UNCHANGED <<runs, actionAttempts, maxAttempts, retryPolicy, stepHasRetryCheck>>






ActionFailed(run, step, failureType) ==
    /\ run \in runs
    /\ stepState[run][step] = "Running"
    /\ IF failureType = "NonRetryable" \/ ~stepHasRetryCheck[run][step] THEN TRUE
       ELSE actionAttempts[run][step] < maxAttempts[run][step]
    /\ LET outcome == FailureOutcome(run, step, failureType) IN
        /\ stepState' = [stepState EXCEPT ![run][step] = outcome.state]
        /\ actionAttempts' = [actionAttempts EXCEPT ![run][step] = outcome.attempts]
        /\ framePC' = [framePC EXCEPT ![run] = outcome.pc]
        /\ last_error' = [last_error EXCEPT ![run][step] = outcome.error]
        /\ UNCHANGED <<maxAttempts, retryPolicy, runs, stepHasRetryCheck>>




StaleCompletionRejected(run, step) ==
    /\ stepState[run][step] = "Running"
    /\ actionAttempts[run][step] > 0
    /\ actionAttempts' = actionAttempts
    /\ framePC' = framePC
    /\ stepState' = stepState
    /\ UNCHANGED <<maxAttempts, retryPolicy, runs, stepHasRetryCheck, last_error>>

TerminalStutter ==
    /\ runs = Runs
    /\ \A run \in Runs, step \in Steps : stepState[run][step] # "Running"
    /\ UNCHANGED <<runs, actionAttempts, framePC, stepState, maxAttempts, retryPolicy, stepHasRetryCheck, last_error>>





Next ==
    \E run \in Runs, step \in Steps, ftype \in {"Retryable", "NonRetryable"} :
        \/ AddRun(run)
        \/ StartStep(run, step)
        \/ ActionFailed(run, step, ftype)
        \/ StaleCompletionRejected(run, step)
        \/ TerminalStutter

vars == <<runs, actionAttempts, framePC, stepState, maxAttempts, retryPolicy, stepHasRetryCheck, last_error>>

ActionFailedRetryable(run, step) == ActionFailed(run, step, "Retryable")





Fairness ==
    \A run \in Runs, step \in Steps : WF_vars(ActionFailedRetryable(run, step))


Spec == Init /\ [][Next]_vars /\ Fairness

TypeOK ==
    /\ runs \in SUBSET Runs
    /\ actionAttempts \in [Runs -> [Steps -> 0..MAX_U16]]
    /\ framePC \in [Runs -> Steps]
    /\ stepState \in [Runs -> [Steps -> StepStates]]
    /\ maxAttempts \in [Runs -> [Steps -> 1..MAX_U16]]
    /\ retryPolicy \in [Runs -> [Steps -> RetryPolicies]]
    /\ stepHasRetryCheck \in [Runs -> [Steps -> BOOLEAN]]
    /\ last_error \in [Runs -> [Steps -> ErrorKinds]]
    /\ \A run \in Runs, step \in Steps : actionAttempts[run][step] <= maxAttempts[run][step]





NoDoubleRetryAfterExhaustion ==
    \A run \in Runs, step \in Steps :
        actionAttempts[run][step] >= maxAttempts[run][step]
            => stepState[run][step] = "Failed"

RetryExhaustionIsTyped ==
    \A run \in Runs, step \in Steps :
        actionAttempts[run][step] >= maxAttempts[run][step]
            => last_error[run][step] = "RetryExhausted"

NoSilentSaturation ==
    \A run \in Runs, step \in Steps :
        stepState[run][step] = "Running"
            => actionAttempts[run][step] < maxAttempts[run][step]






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
