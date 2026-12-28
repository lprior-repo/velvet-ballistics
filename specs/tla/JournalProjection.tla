---- MODULE JournalProjection ----
EXTENDS Naturals, Sequences, TLC

LifecycleIgnored == {"PolicyDecisionEvent", "RunContinuation", "GateDecisionEvent", "CompatibilityDecisionEvent",
                     "GateOpenedEvent", "TenantAdmissionEvent", "GateOpenedBoundEvent", "GateDecisionBoundEvent",
                     "SuspensionDeadlineEvent", "RetryCheckpoint"}
TerminalVariants == {"RunFinished", "RunCancelled", "RunKilled", "RunFailedEvent"}
DispatchStep == {"StepStarted"}
DispatchAction == {"ActionScheduled", "ActionScheduledTicket", "ActionCompletedEvent", "ActionFailedEvent"}
DispatchEnvelope == {"ActionCompletedEnvelope"}
AttemptVariants == {"RunFinished", "RunCancelled", "RunKilled", "RunFailedEvent"} \cup DispatchStep \cup DispatchAction \cup DispatchEnvelope
    \cup {"RetryTimerScheduled", "RetryCheckpoint", "StepFailed", "ActionAbandoned", "SlotWrittenEvent",
          "WaitScheduledEvent", "AskScheduledEvent", "AskAnsweredEvent", "WaitResolvedEvent",
          "RetryScheduledEvent", "AskTimedOutEvent", "RunContinuation", "SuspensionDeadlineEvent"}
Variants == LifecycleIgnored \cup AttemptVariants \cup {"RunAccepted", "RunAdmission", "RunAdmissionBudget",
          "StepSucceeded", "RunResumed", "RunRetried", "RunAnswered", "RunBudgetOriginEvent"}

Lifecycle(v) ==
    CASE v = "StepFailed" \/ v = "ActionFailedEvent" \/ v = "RunFailedEvent" -> "Failed"
      [] v = "RunCancelled" \/ v = "RunKilled" \/ v = "ActionAbandoned" -> "Cancelled"
      [] v = "RunFinished" \/ v = "RunAnswered" -> "Completed"
      [] v \in {"RetryTimerScheduled", "WaitScheduledEvent", "AskScheduledEvent", "AskAnsweredEvent"} -> "WaitingAnswer"
      [] OTHER -> "Active"
Dispatch(v) == CASE v \in DispatchStep -> "Step"
                [] v \in DispatchAction -> "Action"
                [] v \in DispatchEnvelope -> "Envelope"
                [] OTHER -> "Ignore"
Attempt(v) == IF v \in AttemptVariants THEN "Some" ELSE "None"
Terminal(v) == IF v \in TerminalVariants THEN "Yes" ELSE "No"
Latest(v) == IF v \in LifecycleIgnored THEN "Previous" ELSE "Current"

AppendResult(v) == IF v = "RunContinuation" THEN "InvalidEvent" ELSE "Durable"
Probe(v) == CASE v \in DispatchStep -> "StepRegression"
              [] v \in DispatchEnvelope -> "MissingSchedule"
              [] v \in DispatchAction -> "Resolved"
              [] OTHER -> "Unchanged"

VARIABLES event, phase, latest, terminal, route, outcome
vars == <<event, phase, latest, terminal, route, outcome>>
Init == /\ event \in Variants /\ phase = "Ready"
        /\ latest = "Previous" /\ terminal = "No" /\ route = "Ignore"
        /\ outcome = "Pending"
AppendEvent == /\ phase = "Ready" /\ phase' = "Checked"
               /\ outcome' = AppendResult(event)
               /\ UNCHANGED <<event, latest, terminal, route>>
ProjectNext == /\ phase = "Checked" /\ phase' = "Projected"
               /\ UNCHANGED <<event, outcome>>
               /\ latest' = Latest(event)
               /\ terminal' = Terminal(event)
               /\ route' = Dispatch(event)
               /\ PrintT("VBROW:" \o event \o "|" \o Lifecycle(event) \o "|" \o latest'
                         \o "|" \o terminal' \o "|" \o Attempt(event) \o "|" \o outcome
                         \o "|" \o Probe(event) \o "|" \o route')
Next == AppendEvent \/ ProjectNext \/ (phase = "Projected" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(AppendEvent) /\ WF_vars(ProjectNext)
TypeOK == /\ event \in Variants /\ phase \in {"Ready","Checked","Projected"}
          /\ outcome \in {"Pending","Durable","InvalidEvent"}
          /\ latest \in {"Current","Previous"} /\ terminal \in {"Yes","No"}
          /\ route \in {"Ignore","Envelope","Action","Step"}
ProjectionPrefix == /\ (phase # "Projected" => latest = "Previous" /\ terminal = "No" /\ route = "Ignore")
                    /\ (phase # "Ready" => (outcome = "InvalidEvent") = (event = "RunContinuation"))
                    /\ (route # "Ignore" => latest = "Current" /\ Attempt(event) = "Some")
                    /\ (terminal = "Yes" => latest = "Current" /\ route = "Ignore"
                         /\ Lifecycle(event) \in {"Completed","Failed","Cancelled"})
                    /\ (event = "ActionAbandoned" => terminal = "No")
(* A row that gives the whole run an outcome ends it. Only these rows report an
   outcome of something smaller than the run, or of an answer to it. *)
PartialOutcome == {"StepFailed", "ActionFailedEvent", "ActionAbandoned", "RunAnswered"}
RunOutcomeEndsTheRun ==
    phase = "Projected" /\ Lifecycle(event) \in {"Failed", "Cancelled", "Completed"} =>
        (terminal = "Yes" <=> event \notin PartialOutcome)
(* The checkpoint of a failed run stands behind the row that ended the run. The run stays
   what that row made it. *)
ACheckpointKeepsTheEnding ==
    phase = "Projected" /\ event = "RetryCheckpoint" => latest = "Previous" /\ terminal = "No"
Progress == <>(phase = "Projected")
====
