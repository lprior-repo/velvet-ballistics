---- MODULE IpcDispatch ----
EXTENDS Naturals, Sequences, TLC

Routes == [AnswerAsk |-> "handle_answer_ask", CancelRun |-> "handle_cancel_run",
           CompleteAction |-> "handle_complete_action", DrainTrace |-> "handle_drain_trace",
           FailAction |-> "handle_fail_action", Health |-> "handle_health",
           InspectPendingAsk |-> "handle_inspect_pending_ask", InspectRun |-> "handle_inspect_run",
           ListSetAside |-> "handle_list_set_aside", CommandOutcome |-> "handle_command_outcome",
           ListEventsWithStats |-> "handle_list_events_with_stats",
           ListEvents |-> "handle_list_events", Shutdown |-> "handle_shutdown",
           SubmitBoundGateDecision |-> "handle_submit_bound_gate_decision",
           SubmitRun |-> "handle_submit_run", SubmitRunInline |-> "handle_submit_run_inline",
           UnknownCommand |-> "BadRequest"]
Submissions == {"SubmitRun", "SubmitRunInline"}
Scenarios(c) == CASE c \in Submissions -> {"empty", "mismatch", "unresolved", "resolved"}
                  [] c = "CancelRun" -> {"empty", "active", "unknown"}
                  [] c = "UnknownCommand" -> {"empty", "malformed"}
                  [] OTHER -> {"empty", "valid"}
VARIABLES command, scenario, path, pc, queue, active, stopped, response, serve
vars == <<command, scenario, path, pc, queue, active, stopped, response, serve>>
inputs == <<command, scenario, path>>
InitialRuns == IF scenario = "active" THEN 1 ELSE 0
Cancel == command = "CancelRun" /\ scenario = "active"
Admit == command \in Submissions /\ scenario = "resolved"
Reply == CASE command = "Health" -> "Healthy"
           [] command = "Shutdown" -> "ShuttingDown"
           [] command \in Submissions ->
                CASE scenario = "empty" -> "PayloadErrorDecode"
                  [] scenario = "mismatch" -> "CommandPayloadMismatch"
                  [] scenario = "unresolved" -> "WorkflowResolutionRequired"
                  [] OTHER -> IF command = "SubmitRun" THEN "AcceptedRun:71" ELSE "AcceptedRun:72"
           [] Cancel -> "AcceptedRun:41"
           [] command = "CancelRun" /\ scenario = "unknown" -> "RuntimeErrorRunNotFound"
           [] scenario = "valid" /\ command = "InspectPendingAsk" -> "NoPendingAsk"
           [] scenario = "valid" /\ command = "ListSetAside" -> "EmptySetAside"
           [] scenario = "valid" /\ command = "CommandOutcome" -> "UnknownOutcome"
           [] scenario = "valid" /\ command \in {"InspectRun", "ListEventsWithStats", "DrainTrace", "ListEvents", "SubmitBoundGateDecision"}
                -> "RuntimeErrorRunNotFound"
           [] OTHER -> "BadRequest"
Init == /\ command \in DOMAIN Routes /\ scenario \in Scenarios(command) /\ path \in {"direct", "socket"}
        /\ pc = "Receive" /\ queue = 0 /\ active = InitialRuns
        /\ stopped = FALSE /\ response = "-" /\ serve = "NA"
Dispatch == /\ pc = "Receive" /\ pc' = "Dispatched" /\ UNCHANGED inputs
            /\ response' = Reply /\ stopped' = (response' = "ShuttingDown")
            /\ serve' = IF path = "direct" THEN "NA" ELSE IF stopped' THEN "Stopped" ELSE "Continue"
            /\ queue' = IF Cancel THEN queue + 1 ELSE queue
            /\ active' = IF Admit THEN active + 1 ELSE active
Tick == /\ pc = "Dispatched" /\ pc' = "Serviced" /\ queue' = 0 /\ active' = active - queue
        /\ UNCHANGED <<inputs, response, serve, stopped>>
        /\ PrintT("VBROW:" \o command \o "|" \o Routes[command] \o "|" \o scenario \o "|" \o path
                  \o "|" \o response \o "|0|" \o ToString(InitialRuns) \o "|" \o ToString(queue)
                  \o "|" \o ToString(active) \o "|" \o (IF stopped THEN "Stopped" ELSE "Alive")
                  \o "|" \o ToString(queue') \o "|" \o ToString(active') \o "|" \o serve)
Service == Dispatch \/ Tick
Next == Service \/ (pc = "Serviced" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
TypeOK == /\ pc \in {"Receive","Dispatched","Serviced"} /\ queue \in 0..active /\ active \in 0..1
          /\ serve \in {"NA","Stopped","Continue"}
RefusalNoOp == response \in {"BadRequest", "NoPendingAsk", "EmptySetAside", "UnknownOutcome", "WorkflowResolutionRequired",
                            "RuntimeErrorRunNotFound", "PayloadErrorDecode", "CommandPayloadMismatch"}
               => queue = 0 /\ active = InitialRuns /\ ~stopped
CancelDrains == Cancel => /\ queue = (IF pc = "Dispatched" THEN 1 ELSE 0)
                         /\ active = (IF pc = "Serviced" THEN 0 ELSE 1)
                         /\ (pc # "Receive" => response = "AcceptedRun:41")
SubmissionAdmission == command \in Submissions => /\ queue = 0
                         /\ (active = 1 <=> scenario = "resolved" /\ pc # "Receive")
ShutdownStops == /\ (stopped <=> pc # "Receive" /\ command = "Shutdown")
                 /\ (serve = "Stopped" <=> stopped /\ path = "socket")
\* A client that reads "accepted" can point at a run this server holds.
AcceptedNamesARun == pc = "Dispatched" /\ response \in {"AcceptedRun:41", "AcceptedRun:71", "AcceptedRun:72"}
                     => active = 1
Progress == <> (pc = "Serviced")
====
