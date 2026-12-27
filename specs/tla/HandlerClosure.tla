---- MODULE HandlerClosure ----
EXTENDS ShardGraph
CI == INSTANCE ControlInventory WITH layer <- "", owner <- "", live <- ""
VARIABLES command, reached
state == <<command, reached>>
Root(h) == IF h = "SetShuttingDown" THEN "set_shutting_down" ELSE h
Entry(c) == LET r == CI!Route(c) IN {Root(r[4]), Root(r[5])} \ {"None"}
Expand(s) == s \cup UNION {Children[h] : h \in s}
Closed == Expand(reached) = reached
Init == /\ command \in CI!ShardCommands
        /\ reached = Entry(command)
Next == /\ UNCHANGED command
        /\ reached' = Expand(reached)
Spec == Init /\ [][Next]_state /\ WF_state(Next)
Bound == /\ reached \subseteq DOMAIN Children
         /\ Entry(command) \subseteq reached
         /\ CI!Replay(command, CI!Route(command)[4])[1] # ""
         /\ CI!Replay(command, CI!Route(command)[4])[2] # ""
Stops == {"Cancel", "IpcCancel", "Kill"}
StopOnly == /\ ("stop_run" \in reached => command \in Stops)
            /\ (command \in Stops /\ Closed =>
                   {"stop_run", "reserve_cancel_kill_terminalization", "append_cancel_terminal_events",
                    "append_kill_terminal_events", "retire_run_gates"} \subseteq reached)
Only(h, commands) == /\ (h \in reached => command \in commands)
                     /\ (Closed /\ command \in commands => h \in reached)
GateRegistry == /\ GateSites = (
                    "Shard__open_gate" :> "legacy_insert" @@
                    "Shard__register_open_bound_gate" :> "bound_insert" @@
                    "Shard__apply_gate_decision_effects" :> "legacy_swap_remove__legacy_get_mut__delegate" @@
                    "Shard__apply_bound_gate_decision_effects" :> "bound_shift_remove__bound_get_mut__delegate" @@
                    "Shard__ensure_gate_run_state" :> "legacy_swap_remove" @@
                    "Shard__open_bound_gate_for_decision" :> "bound_shift_remove" @@
                    "Shard__retire_run_gates" :> "legacy_retain__bound_retain" @@
                    "Shard__reserve_open_gate_slot" :> "legacy_try_reserve__bound_try_reserve" @@
                    "RecoverRunCommand__with_open_gates" :> "legacy_replace" @@
                    "RecoverRunCommand__with_bound_open_gates" :> "bound_replace" @@
                    "Continuation__take" :> "legacy_take__bound_take" @@
                    "RecoveredGates__reserve_slots" :> "legacy_try_reserve__bound_try_reserve" @@
                    "RecoveredGates__publish" :> "legacy_insert__bound_insert")
                /\ Only("register_open_bound_gate", {"OpenBoundGate"})
                /\ Only("reserve_open_gate_slot", {"OpenGate", "OpenBoundGate"})
                /\ Only("apply_gate_decision_effects", {"SubmitGateDecision"})
                /\ Only("apply_bound_gate_decision_effects", {"SubmitBoundGateDecision"})
                /\ Only("ensure_gate_run_state", {"SubmitGateDecision", "EscalateGate"})
                /\ Only("open_bound_gate_for_decision", {"SubmitBoundGateDecision", "EscalateBoundGate"})
                /\ Only("via_RecoveredGates__reserve_slots", {"Recover"})
Submit == {"Submit", "SubmitPrePersisted", "SubmitTenantScoped", "SubmitWithLifetimeCap",
           "SubmitWithContracts", "SubmitWithInputs", "SubmitWithInputsAndContracts", "SubmitTenantWithInputsAndContracts"}
Handoffs == /\ Only("via_Submission__admit", Submit)
            /\ Only("via_Header__append_batch", Submit)
            /\ Only("via_submit_phases__publish_admission", Submit)
            /\ Only("via_Continuation__resume", {"Recover"})
            /\ Only("via_RecoveredGates__publish", {"Recover"})
            /\ Only("via_prefix__load", {"ActivateOwnedSubmission"})
            /\ Only("append_legacy_gate_failure_strict", {"SubmitGateDecision", "EscalateGate"})
            /\ Only("append_bound_gate_failure_strict", {"SubmitBoundGateDecision", "EscalateBoundGate"})
Restricted == /\ Handoffs
              /\ Only("append_resumed_event", {"Resume", "SubmitGateDecision", "SubmitBoundGateDecision"})
              /\ Only("settle_delivery", {"IpcCancel", "SubmitBoundGateDecision"})
              /\ Only("validate_timer_authority", {"TimerFired"})
              /\ Only("publish_owned_activation", {"ActivateOwnedSubmission"})
              /\ Only("restore_and_resume_unowned_recovery", {"Recover"})
              /\ Only("commit_ask_answer", {"AskAnswered", "IpcAskAnswered"})
              /\ (command = "Shutdown" => reached = {"set_shutting_down"})
              /\ (command = "Inspect" => reached \subseteq {"handle_inspect", "snapshot_run", "run_state_get"})
Parents == /\ \A h \in reached : "publish_awaiting_action_plan" \in Children[h] => h = "commit_awaiting_action_plan"
           /\ \A h \in reached : "append_resumed_event" \in Children[h] => h = "resume_and_drive"
           /\ \A h \in reached : "resume_and_drive" \in Children[h] => h = "handle_resume"
           /\ \A h \in reached : "reserve_cancel_kill_terminalization" \in Children[h] => h = "stop_run"
Progress == <>Closed
====
