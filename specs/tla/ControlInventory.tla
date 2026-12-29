---- MODULE ControlInventory ----
EXTENDS Naturals, TLC
S == INSTANCE StepState WITH StepId <- {0}, step_state <- [i \in {0} |-> "Pending"]

Life == {"Pending", "Active", "WaitingAnswer", "Completed", "Cancelled", "Failed"}
Commands == {"Cancel", "Resume", "Retry", "Answer"}
Allowed(s,c) == \/ s = "Active" /\ c = "Cancel"
                \/ s = "WaitingAnswer" /\ c \in {"Cancel", "Answer"}
                \/ s = "Failed" /\ c = "Retry"
Owners == {"Missing", "Installed", "CheckedOut", "Terminal"}
Stored == {"Initial", "Running", "Resumable", "Resuming"}
Clear == {"Fail", "DriveFinished", "TerminalRemove"}
Events == {"Submit", "Resume", "ResumeRollback", "DriveContinue", "AwaitAction", "AwaitTimer"} \cup Clear
Writes == Stored \cup {"Failed"}
Target(op) == CASE op \in Writes -> op
               [] op = "Submit" -> "Initial"
               [] op = "Resume" -> "Resuming"
               [] op = "DriveContinue" -> "Running"
               [] op \in Clear -> "None"
               [] OTHER -> "Resumable"
Result(o,op) == CASE op \in Clear -> "Ok"
                 [] op = "Failed" -> "TerminalSplit"
                 [] o = "Missing" -> "NotFound"
                 [] o = "Terminal" -> "AlreadyExists"
                 [] OTHER -> "Ok"
Forms(o) == IF o \in {"Installed", "CheckedOut"} THEN Stored \cup {"None"} ELSE {"None"}
Routes == {
    <<"Submit","dispatch_basic_submit","Direct","handle_submit","None">>,
    <<"SubmitPrePersisted","dispatch_basic_submit","Direct","handle_submit_pre_persisted","None">>,
    <<"SubmitWithLifetimeCap","dispatch_basic_submit","Direct","handle_submit_with_lifetime_cap","None">>,
    <<"SubmitTenantScoped","dispatch_tenant_submit","Direct","handle_submit_tenant_scoped","None">>,
    <<"SubmitTenantWithInputsAndContracts","dispatch_tenant_submit","dispatch_tenant_inputs","handle_submit_tenant_with_inputs_contracts","None">>,
    <<"SubmitWithInputs","dispatch_input_submit","Direct","handle_submit_with_inputs","None">>,
    <<"SubmitWithContracts","dispatch_input_submit","Direct","handle_submit_with_contracts","None">>,
    <<"SubmitWithInputsAndContracts","dispatch_input_submit","dispatch_inputs_and_contracts","handle_submit_with_inputs_and_contracts","None">>,
    <<"OpenGate","dispatch_legacy_gate","Direct","open_gate","None">>,
    <<"SubmitGateDecision","dispatch_legacy_gate","Direct","submit_gate_decision","None">>,
    <<"EscalateGate","dispatch_legacy_gate","Direct","escalate_timed_out_gate","None">>,
    <<"OpenBoundGate","dispatch_bound_gate","Direct","open_bound_gate","None">>,
    <<"SubmitBoundGateDecision","dispatch_bound_gate","Direct","deliver_bound_gate_decision","submit_bound_gate_decision">>,
    <<"EscalateBoundGate","dispatch_bound_gate","Direct","escalate_timed_out_bound_gate","None">>,
    <<"ActionCompleted","dispatch_action_completion","Direct","handle_action_completion","None">>,
    <<"RegisteredActionCompleted","dispatch_action_completion","Direct","handle_registered_action_completion","None">>,
    <<"ActionCompletedLegacy","dispatch_action_completion","Direct","reject_legacy_action_completion","None">>,
    <<"IpcActionCompleted","dispatch_ipc_action_delivery","Direct","require_pending_action_ownership","handle_action_completion">>,
    <<"IpcActionFailed","dispatch_ipc_action_delivery","Direct","require_pending_action_ownership","handle_action_failure">>,
    <<"ActionFailed","dispatch_resolution","Direct","handle_action_failure","None">>,
    <<"RuntimeActionFailed","dispatch_resolution","Direct","handle_action_failure","None">>,
    <<"AskAnswered","dispatch_resolution","Direct","handle_ask_answer","None">>,
    <<"IpcAskAnswered","dispatch_resolution","Direct","handle_ipc_ask_answer","None">>,
    <<"ActivateOwnedSubmission","dispatch_activation","Direct","handle_owned_activation","None">>,
    <<"Recover","dispatch_activation","Direct","handle_recover","None">>,
    <<"Resume","dispatch_activation","Direct","handle_resume","drive_one_pending_run">>,
    <<"IpcCancel","dispatch_ipc_delivery","Direct","settle_delivery","handle_cancel">>,
    <<"TimerFired","dispatch_lifecycle","Direct","handle_timer","None">>,
    <<"Cancel","dispatch_lifecycle","Direct","handle_cancel","None">>,
    <<"Kill","dispatch_lifecycle","Direct","handle_kill","None">>,
    <<"Inspect","dispatch_lifecycle","Direct","handle_inspect","None">>,
    <<"Shutdown","dispatch_lifecycle","Direct","SetShuttingDown","None">>
}
ShardCommands == {r[1] : r \in Routes}
Route(c) == CHOOSE r \in Routes : r[1] = c
(* The sender was already told "accepted": the command runs first, then its outcome is settled. *)
Settled(r) == r[4] \in {"settle_delivery","deliver_bound_gate_decision"}
Payload(c) ==
    CASE c \in {"Submit","SubmitPrePersisted"} -> "run__workflow__caps"
      [] c = "SubmitWithLifetimeCap" -> "run__workflow__caps__max_run_time_seconds"
      [] c = "SubmitTenantScoped" -> "run__workflow__caps__tenant"
      [] c = "SubmitWithInputs" -> "run__workflow__inputs__caps"
      [] c = "SubmitWithContracts" -> "run__workflow__caps__action_contracts"
      [] c = "SubmitWithInputsAndContracts" -> "run__workflow__inputs__caps__action_contracts"
      [] c = "SubmitTenantWithInputsAndContracts" -> "run__workflow__inputs__caps__action_contracts__tenant"
      [] c \in {"OpenGate","OpenBoundGate"} -> "gate__opened_at_ms__requester"
      [] c = "SubmitGateDecision" -> "run__input"
      [] c = "SubmitBoundGateDecision" -> "run__input__operator_trust"
      [] c \in {"EscalateGate","EscalateBoundGate"} -> "run__gate__now_ms"
      [] c \in {"ActionCompleted","IpcActionCompleted"} -> "ticket__output"
      [] c = "RegisteredActionCompleted" -> "ticket__receipt__output"
      [] c = "ActionCompletedLegacy" -> "run__step"
      [] c \in {"ActionFailed","RuntimeActionFailed","IpcActionFailed"} -> "ticket__failure"
      [] c \in {"AskAnswered","IpcAskAnswered"} -> "answer"
      [] c = "ActivateOwnedSubmission" -> "run__expected_source_digest"
      [] c = "Recover" -> "command"
      [] c \in {"Resume","IpcCancel"} -> "run"
      [] c = "TimerFired" -> "run__generation__deadline__kind"
      [] c \in {"Cancel","Kill"} -> "run__reason"
      [] c = "Inspect" -> "run__correlation"
      [] c = "Shutdown" -> "Empty"
Disposition(c) ==
    CASE c = "Shutdown" -> "Stop"
      [] c = "Inspect" -> "Publish"
      [] c = "Resume" -> "ResumeOrDrive"
      [] c \in {"IpcActionCompleted","IpcActionFailed"} -> "CheckOwnership"
      [] c = "RuntimeActionFailed" -> "MapMissingRun"
      [] c = "IpcCancel" -> "Settle"
      [] c = "SubmitBoundGateDecision" -> "SettleFromSocket"
      [] OTHER -> "Propagate"
Replay(c,h) ==
    CASE c = "IpcCancel" \/ h = "deliver_bound_gate_decision" ->
             <<"DeliverySettlement","delivery_model_replays_tlc_settlements">>
      [] Route(c)[2] \in {"dispatch_basic_submit","dispatch_tenant_submit","dispatch_input_submit"} ->
             <<"SubmissionCommands","submission_model_replays_tlc_commands">>
      [] Route(c)[2] \in {"dispatch_legacy_gate","dispatch_bound_gate"} ->
             <<"GateLifecycle","gate_lifecycle_model_replays_tlc_decisions">>
      [] c \in {"ActionCompleted","IpcActionCompleted","ActionCompletedLegacy"} ->
             <<"ActionBoundary","action_boundary_model_replays_tlc_effects">>
      [] c = "RegisteredActionCompleted" -> <<"RegisteredDelivery","registered_model_replays_tlc_receipts">>
      [] c \in {"ActionFailed","RuntimeActionFailed","IpcActionFailed"} ->
             <<"RetryFSM","retry_failure_model_replays_tlc_decisions">>
      [] c \in {"AskAnswered","IpcAskAnswered"} ->
             <<"AskCommit","handle_ask_answer_batch_append_failures_leave_no_partial_rows">>
      [] c = "ActivateOwnedSubmission" -> <<"OwnedActivation","owned_activation_replays_tlc_prefixes">>
      [] c = "Recover" -> <<"RecoverCommand","recover_command_replays_tlc_outcomes">>
      [] c = "Resume" -> <<"ResumeBoundary","resume_model_replays_tlc_journal_outcomes">>
      [] c = "TimerFired" -> <<"WaitRecovery","repeated_timer_dst_replays_every_tlc_edge">>
      [] c \in {"Cancel","Kill"} -> <<"TerminalCommands","terminal_model_replays_tlc_stop_outcomes">>
      [] c \in {"Inspect","Shutdown"} -> <<"ShardScheduler","scheduler_model_replays_tlc_queues">>
Handler(h) ==
    CASE h \in {"handle_submit","handle_submit_with_inputs"} ->
             "persist__handle_submit_with_inputs_contracts_and_header_mode"
      [] h = "handle_submit_pre_persisted" -> "pre_persisted__handle_submit_with_inputs_contracts_and_header_mode"
      [] h = "handle_submit_with_lifetime_cap" -> "Some__SubmitOptions__handle_submit_with_inputs_contracts_and_header_mode"
      [] h = "handle_submit_tenant_scoped" -> "Some__persist__handle_submit_with_inputs_contracts_and_header_mode"
      [] h \in {"handle_submit_with_contracts","handle_submit_with_inputs_and_contracts"} ->
             "clone__validate_submit_admission_with_contracts__try__persist__handle_submit_with_inputs_contracts_and_header_mode"
      [] h = "handle_submit_tenant_with_inputs_contracts" ->
             "clone__validate_submit_admission_with_contracts__try__Some__persist__handle_submit_with_inputs_contracts_and_header_mode"
      [] h = "open_gate" ->
             "if__var_self__var_run__run_state_contains__not__then__RunNotFound__Err__return__end__if__var_self__field_open_gates__var_gate__field_id__ref__contains_key__or__var_self__field_bound_open_gates__var_gate__field_id__ref__contains_key__then__GateAlreadyOpen__Err__return__end__check_gate_suspendable__try__reserve_open_gate_slot__try__clone__clone__append_gate_opened_strict__try__AwaitAction__apply__try__OpenGate__insert__Ok"
      [] h = "open_bound_gate" ->
             "if__var_self__var_run__run_state_contains__not__then__RunNotFound__Err__return__end__run_state_get__RunNotFound__ok_or__try__check_bound_binding__try__validate_bound_open__try__check_not_future__try__if__var_self__field_open_gates__var_gate__field_gate__field_id__ref__contains_key__or__var_self__field_bound_open_gates__var_gate__field_gate__field_id__ref__contains_key__then__GateAlreadyOpen__Err__return__end__check_bound_gate_suspendable__try__register_open_bound_gate"
      [] h = "submit_gate_decision" ->
             "submission_time__try__check_timestamp_not_future__try__open_legacy_gate_for__try__check_live_processing_window__GateEvaluationFailed__map_err__try__as_ref__check_gate_delegate__try__evaluate_decision__GateEvaluationFailed__map_err__try__if__input_decision_Deny__then__fail_legacy_gate_run__try__else__clone__append_gate_decision_strict__try__apply_gate_decision_effects__try__end__Ok"
      [] h = "submit_bound_gate_decision" ->
             "submission_time__try__check_timestamp_not_future__try__open_bound_gate_for_decision__try__check_processing_deadline__try__as_ref__check_bound_gate_submitter__try__evaluate_bound_gate_decision__try__verify_bound_gate_authority__try__if__decision_Deny__then__clone__fail_bound_gate_run__try__Ok__return__end__clone__append_gate_decision_bound_strict__try__apply_bound_gate_decision_effects__try__Ok"
      [] h = "escalate_timed_out_gate" ->
             "open_legacy_gate_for__try__evaluate_timeout__GateEvaluationFailed__map_err__try__fail_legacy_gate_run__try__Ok"
      [] h = "escalate_timed_out_bound_gate" ->
             "check_not_future__try__open_bound_gate_for_decision__try__run_state_get__RunNotFound__ok_or__try__check_bound_binding__try__evaluate_bound_gate_timeout__try__clone__fail_bound_gate_run__try__Ok"
      [] h = "require_pending_action_ownership" ->
             "if__var_self__var_ticket__field_run__run_state_contains__not__then__RunNotFound__Err__return__end__require_closed_action_gates__try__match__var_self__var_ticket__field_run__pending_action_get__some_pending__var_pending__var_ticket__ref__same_invocation__then__require_current_fencing_token__some_pending__var_self__var_ticket__var_pending__stale_run_attempt__then__StaleAttempt__Err__some_pending__var_self__var_ticket__var_pending__stale_action_attempt__then__StaleAttempt__Err__other_or_missing__InvalidActionCompletion__Err__end"
      [] h = "handle_action_completion" -> "reject_unregistered_completion__try__apply_action_completion"
      [] h = "reject_legacy_action_completion" ->
             "if__var_self__var_run__run_state_contains__not__then__RunNotFound__Err__return__end__require_closed_action_gates__try__InvalidActionCompletion__Err"
      [] h = "handle_registered_action_completion" ->
             "registered_action_context__try__executor_catalog__InvalidActionCompletion__ok_or__try__validate_receipt__InvalidActionCompletion__map_err__try__if__var_output__ne__var_context__field_output__or__var_receipt__value__ne__var_context__field_value__then__InvalidActionCompletion__Err__return__end__apply_action_completion"
      [] h = "handle_action_failure" ->
        "require_pending_action_ownership__try__ticket_with_retry_capacity__try__run_state_get__RunNotFound__ok_or__try__preflight_action_failure__try__if__var_preflight__field_outcome__eq__var_ActionFailureOutcome__var_RetryNow__then__can_retry__try__remember_failed__try__end__if__var_self__var_run__var_preflight__ref__var_code__commit_immediate_retry__try__then__Ok__return__end__if__var_preflight__field_outcome__eq__var_ActionFailureOutcome__var_FailRun__then__commit_terminal_action_failure__return__end__if__var_preflight__field_outcome__eq__var_ActionFailureOutcome__var_DriveHandler__then__commit_handled_failure__return__end__prepare_retry_timer__try__as_ref__append_retryable_action_failure__try__if__var_budget_exceeded__then__fail_command_run_on_journal_budget__return__end__apply_action_failure_frame__try__record_action_failure__finish_action_failure"
      [] h = "handle_ask_answer" -> "validate_ask_answer_request__try__validate_pending_ask_answer__try__commit_ask_answer"
      [] h = "handle_ipc_ask_answer" -> "if__var_self__var_answer__owns_pending_ask_answer__not__then__from__record_dropped_command__Ok__return__end__validate_ask_answer_request__try__commit_ask_answer"
      [] h = "handle_owned_activation" -> "validate_owned_activation_capacity__try__load__try__prepare_run_slots__try__prepare_owned_state__try__publish_owned_activation"
      [] h = "handle_recover" ->
             "if__var_self__var_command__field_run__owns_run__then__RunAlreadyExists__Err__return__end__terminal_position__restore_and_resume_unowned_recovery__return__capture_retry_position_and_reason__restore_and_resume_unowned_recovery__Ok__return__if__var_self__var_run__terminal_runs_contains__then__Err__return__end__match__var_self__var_run__var_position__var_withheld__restore_refused_terminal__arm_Ok__Err__arm_Err_failure__rollback_failed__Err__end"
      [] h = "handle_resume" ->
             "validate_run_exists__try__if__var_self__var_run__open_gate_for__some_gate__then__GateOpen__Err__return__end__get_runtime_state_or_running__eq__Running__eq__Resumable__pending_retry_timer__has_live_suspension__resume_decision__match__var_decision__arm_crate_shard_resume_decision_ResumeDecision_AlreadyRunning__AlreadyRunning__resume_receipt__Ok__arm_crate_shard_resume_decision_ResumeDecision_AlreadySuspended__gate_compat_for_resume__journal_append_failed_with_source__map_err__try__AlreadySuspended__resume_receipt__Ok__arm_crate_shard_resume_decision_ResumeDecision_NotResumable__NotResumable__Err__arm_crate_shard_resume_decision_ResumeDecision_Drive__resume_and_drive__end"
      [] h = "drive_one_pending_run" -> "next_pending_run__Ok__return__shift_remove_entry__RunNotFound__ok_or__try__insert__if__var_self__var_run__end_run_without_history__try__then__Ok__return__end__drive_run"
      [] h = "handle_timer" ->
             "match__var_self__var_run__var_generation__var_deadline__var_kind__validate_timer_authority__try__arm_TimerFireDisposition_Fire_timer__arm_TimerFireDisposition_FailWithoutSuccessor__fail_wait_without_successor__return__end__if__var_kind__eq__var_PendingTimerKind__var_Ask__then__handle_ask_timeout__return__end__if__var_self__var_run__pending_retry_timer__then__handle_retry_timer__return__end__reserve_checked_out_run_slot__try__WaitResolved__if__var_self__var_run__var_resolved__array__append_command_journal_events__try__then__fail_command_run_on_journal_budget__return__end__take_run_state__try__drive_resolved_timer"
      [] h = "handle_cancel" -> "Cancel__stop_run"
      [] h = "handle_kill" -> "Kill__stop_run"
      [] h = "handle_inspect" -> "snapshot_run__Some__set_inspect_response"
      [] h = "SetShuttingDown" -> "set_shutting_down"
      [] h \in {"settle_delivery","deliver_bound_gate_decision"} -> "exact_body"
HandlerRow(c,h) == PrintT(<<"ShardHandler",c,h,Replay(c,h)[1],Replay(c,h)[2],Handler(h)>>)
AnswerFailures == {"NotAsk", "Resolved", "StaleBoundary", "MissingAdmission",
                   "ForeignWorkflow", "InvalidArtifact", "InvalidStep", "InvalidHistory"}
VARIABLES layer, owner, live
vars == <<layer, owner, live>>
Init == \/ /\ layer = "Step" /\ owner \in {"Frame", "FrameMissingStep"} /\ live \in S!StateNames
        \/ /\ layer = "Lifecycle" /\ owner = "Workflow" /\ live \in Life
        \/ /\ layer = "Journal" /\ owner = "Lifecycle" /\ live \in Life
        \/ /\ layer = "HistoryGuard" /\ owner \in {"ForeignRun","SequenceGap"} /\ live \in Life \ {"Pending"}
        \/ /\ layer = "AnswerGuard" /\ owner \in AnswerFailures /\ live = "WaitingAnswer"
        \/ /\ layer = "Shard" /\ owner \in Owners /\ live \in Forms(owner)
        \/ /\ layer = "ShardDispatch" /\ owner \in ShardCommands /\ live = "Queued"
Step(n) == LET outcome == IF owner = "FrameMissingStep" THEN "OutOfBounds"
                          ELSE IF S!IsValidTransition(live,n) THEN "Ok" ELSE "Invalid"
           IN /\ live' = IF outcome = "Ok" THEN n ELSE live
              /\ PrintT(<<layer,owner,live,n,outcome,live'>>)
Command(c) == /\ UNCHANGED live
              /\ PrintT(<<layer,owner,live,c,IF Allowed(live,c) THEN "Ok" ELSE "Invalid",
                          IF live \in {"Completed","Cancelled"} THEN "Terminal" ELSE "Nonterminal">>)
JournalResult(s,c) ==
    CASE Allowed(s,c) ->
            (CASE c = "Cancel" -> "AppendRunCancelled"
               [] c = "Resume" -> "AppendRunResumed"
               [] c = "Retry" -> "AppendRunRetried"
               [] c = "Answer" -> "AppendRunAnswered")
      [] <<s,c>> \in {<<"Cancelled","Cancel">>, <<"Active","Resume">>,
                      <<"Active","Retry">>, <<"Completed","Answer">>} -> "Duplicate"
      [] (s = "Completed" /\ c # "Answer") \/ (s = "Cancelled" /\ c \in {"Retry","Answer","Resume"})
         \/ (s \in {"Active","Failed"} /\ c = "Answer") -> "Stale"
      [] OTHER -> "Invalid"
JournalNext(s,r) == CASE r = "AppendRunCancelled" -> "Cancelled"
                      [] r = "AppendRunAnswered" -> "Active"
                      [] r \in {"AppendRunResumed","AppendRunRetried"} -> "Active"
                      [] OTHER -> s
Journal(c) == LET r == JournalResult(live,c)
              IN /\ live' = JournalNext(live,r)
                 /\ PrintT(<<layer,owner,live,c,r,live'>>)
Dispatch(op) == LET r == Result(owner,op) IN
                /\ live' = IF r = "Ok" THEN Target(op) ELSE live
                /\ PrintT(<<layer,owner,live,op,r,live'>>)
DispatchEnds == {"Done","Error"}
Decisions(r) == CASE r[4] = "require_pending_action_ownership" ->
                         {"Owned","Refused","OwnershipError"}
                  [] r[4] = "handle_resume" -> {"AlreadyRunning","Resumed","ResumeError"}
                  [] Settled(r) -> {"Applied","Refused","RunEnded","Stop"}
                  [] OTHER -> {}
Follow(r,d) == CASE d \in {"Owned","AlreadyRunning"} -> r[5]
                 [] d \in {"OwnershipError","ResumeError","Stop"} -> "Error"
                 [] OTHER -> "Done"
RouteStep == /\ layer = "ShardDispatch"
             /\ LET r == Route(owner) IN
                \/ /\ live = "Queued" /\ live' = r[2]
                   /\ PrintT(<<layer,owner,r[2],r[3],r[4],r[5]>>)
                   /\ PrintT(<<"ShardPayload",owner,Payload(owner),
                               IF owner = "ActionCompletedLegacy" THEN "run" ELSE Payload(owner),
                               Disposition(owner),"FinishQuota">>)
                \/ /\ live = r[2] /\ live' = IF r[3] = "Direct" THEN r[4] ELSE r[3]
                \/ /\ r[3] # "Direct" /\ live = r[3] /\ live' = r[4]
                \/ /\ live = r[4]
                   /\ live' \in IF r[5] = "None" THEN {"Done"}
                               ELSE IF Settled(r) THEN {r[5]} ELSE Decisions(r)
                   /\ HandlerRow(owner,r[4])
                \/ /\ live \in Decisions(r)
                   /\ live' = Follow(r,live)
                   /\ PrintT(<<"ShardBranch",owner,r[4],live,live',r[5]>>)
                \/ /\ r[5] # "None" /\ live = r[5]
                   /\ live' \in IF Settled(r) THEN Decisions(r) ELSE DispatchEnds
                   /\ HandlerRow(owner,r[5])
                \/ /\ live \in DispatchEnds /\ UNCHANGED live
Next == /\ UNCHANGED <<layer,owner>>
        /\ CASE layer = "Step" -> \E n \in S!StateNames : Step(n)
             [] layer = "Lifecycle" -> \E c \in Commands : Command(c)
             [] layer = "Journal" -> \E c \in Commands : Journal(c)
             [] layer = "HistoryGuard" -> \E c \in Commands :
                    /\ UNCHANGED live
                    /\ PrintT(<<layer,owner,live,c,"ReplayCorruption",live'>>)
             [] layer = "AnswerGuard" -> /\ UNCHANGED live
                                          /\ PrintT(<<layer,owner,live,"Answer","Stale",live'>>)
             [] layer = "ShardDispatch" -> RouteStep
             [] OTHER -> \E op \in Events \cup Writes : Dispatch(op)
Spec == Init /\ [][Next]_vars /\ WF_vars(UNCHANGED <<layer,owner>> /\ RouteStep)
Typed == IF layer = "ShardDispatch"
         THEN /\ owner \in ShardCommands
              /\ \A r \in Routes : r[1] = owner => r = Route(owner)
              /\ LET r == Route(owner) IN
                 /\ (r[5] = "None") <=> (Decisions(r) = {})
                 /\ live \in ({"Queued",r[2],r[3],r[4],r[5]} \ {"Direct","None"}) \cup Decisions(r) \cup DispatchEnds
         ELSE Init
DispatchProgress == layer = "ShardDispatch" => <> (live \in DispatchEnds)
GuardBeforeDelivery == [][layer = "ShardDispatch" /\ ~Settled(Route(owner)) =>
    LET r == Route(owner) IN
    /\ (live' = r[5] => live = IF owner = "Resume" THEN "AlreadyRunning" ELSE "Owned")
    /\ (live \in {"Owned","AlreadyRunning"} => live' = r[5])
    /\ (live \in {"Refused","Resumed"} => live' = "Done")
    /\ (live \in {"OwnershipError","ResumeError"} => live' = "Error")
    /\ (r[5] # "None" /\ live = r[4] => live' \in Decisions(r))]_vars
(* No outcome of an acknowledged command reaches the tick loop unsettled, and only Stop ends it. *)
SettledBeforeEnd == [][layer = "ShardDispatch" /\ Settled(Route(owner)) =>
    LET r == Route(owner) IN
    /\ (live' \in Decisions(r) => live = r[5])
    /\ (live' \in DispatchEnds /\ live \notin DispatchEnds => live \in Decisions(r))
    /\ (live = "Stop" => live' = "Error")
    /\ (live \in Decisions(r) \ {"Stop"} => live' = "Done")]_vars
OwnershipStable == [][UNCHANGED <<owner,layer>>]_vars
TerminalStepStable == [][layer = "Step" /\ live \in {"Failed","Skipped","Cancelled"} => live' = live]_vars
MissingStepStable == [][owner = "FrameMissingStep" => live' = live]_vars
JournalClosed == [][layer = "Journal" /\ live \in {"Pending","Completed"} => live' = live]_vars
AnswerGuardStable == [][(layer \in {"AnswerGuard","HistoryGuard"}) => live' = live]_vars
====
