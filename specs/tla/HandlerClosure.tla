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
         /\ CI!Replay(command)[1] # ""
         /\ CI!Replay(command)[2] # ""
StopOnly == /\ ("stop_run" \in reached => command \in {"Cancel", "Kill"})
            /\ (command \in {"Cancel", "Kill"} /\ Closed =>
                   {"stop_run", "reserve_cancel_kill_terminalization", "append_cancel_terminal_events",
                    "append_kill_terminal_events", "retire_run_gates"} \subseteq reached)
Only(h, commands) == /\ (h \in reached => command \in commands)
                     /\ (Closed /\ command \in commands => h \in reached)
Restricted == /\ Only("append_resumed_event", {"Resume", "SubmitGateDecision", "SubmitBoundGateDecision"})
              /\ Only("validate_timer_authority", {"TimerFired"})
              /\ Only("publish_owned_activation", {"ActivateOwnedSubmission"})
              /\ Only("restore_and_resume_unowned_recovery", {"Recover"})
              /\ Only("commit_ask_answer", {"AskAnswered", "IpcAskAnswered"})
              /\ (command = "Shutdown" => reached = {"set_shutting_down"})
              /\ (command = "Inspect" => reached \subseteq {"handle_inspect", "snapshot_run", "run_state_get"})
Parents == /\ \A h \in reached : "publish_awaiting_action_plan" \in Children[h] => h = "commit_awaiting_action_plan"
           /\ \A h \in reached : "append_resumed_event" \in Children[h] => h = "handle_resume"
           /\ \A h \in reached : "reserve_cancel_kill_terminalization" \in Children[h] => h = "stop_run"
Progress == <>Closed
====
