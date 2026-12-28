---- MODULE FrameAccounting ----
EXTENDS Naturals, Sequences, TLC

Programs == [Counter |-> << <<"charge_executed", 3>>, <<"increment_executed", 1>>,
                            <<"charge_executed", 1>>, <<"increment_executed", 1>>,
                            <<"charge_executed", 0>>, <<"charge_executed", 1>>,
                            <<"increment_executed_checked", 1>>, <<"set_pc", 1>> >>,
             Cursor |-> << <<"set_pc", 1>>, <<"set_pc", 2>>, <<"set_pc_checked", 65535>>,
                           <<"increment_executed_checked", 1>>, <<"set_pc_checked", 0>>,
                           <<"increment_executed_checked", 1>>, <<"set_pc", 65535>>,
                           <<"increment_executed_checked", 1>> >>,
             Lanes |-> << <<"set_max_parallel_in_flight", 2>>, <<"add_parallel_in_flight", 2>>,
                          <<"add_parallel_in_flight", 1>>, <<"add_parallel_in_flight", 65535>>,
                          <<"sub_parallel_in_flight", 3>>, <<"sub_parallel_in_flight", 2>>,
                          <<"set_max_parallel_in_flight", 65535>>, <<"add_parallel_in_flight", 65535>> >>]
VARIABLES scenario, turn, frame, prior, result
vars == <<scenario, turn, frame, prior, result>>
Seed == [pc |-> 0, room |-> 2, active |-> 0, limit |-> 65535]
Init == /\ scenario \in DOMAIN Programs /\ turn = 0 /\ frame = Seed /\ prior = Seed /\ result = "Ok"
CursorOp(op) == op \in {"set_pc", "set_pc_checked"}
CostOp(op) == op \in {"charge_executed", "increment_executed", "increment_executed_checked"}
Verdict(op,n) == CASE CursorOp(op) /\ n >= 2 -> IF op = "set_pc" THEN "InvalidPC" ELSE "None"
                   [] CostOp(op) /\ n > frame.room -> IF op = "increment_executed_checked" THEN "None" ELSE "CounterOverflow"
                   [] op = "add_parallel_in_flight" /\ frame.active + n > frame.limit ->
                       IF frame.active + n > 65535 THEN "Overflow" ELSE "Limit"
                   [] op = "sub_parallel_in_flight" /\ n > frame.active -> "Underflow"
                   [] OTHER -> "Ok"
Apply(op,n) == CASE CursorOp(op) -> [frame EXCEPT !.pc = n]
                 [] CostOp(op) -> [frame EXCEPT !.room = @ - n]
                 [] op = "set_max_parallel_in_flight" -> [frame EXCEPT !.limit = n]
                 [] op = "add_parallel_in_flight" -> [frame EXCEPT !.active = @ + n]
                 [] op = "sub_parallel_in_flight" -> [frame EXCEPT !.active = @ - n]
Done == turn = Len(Programs[scenario])
Step == /\ ~Done /\ UNCHANGED scenario /\ turn' = turn + 1 /\ prior' = frame
        /\ LET action == Programs[scenario][turn + 1]
               op == action[1]
               n == action[2]
           IN /\ result' = Verdict(op,n)
              /\ frame' = IF result' = "Ok" THEN Apply(op,n) ELSE frame
              /\ PrintT("VBROW:" \o scenario \o "|" \o ToString(turn') \o "|" \o op \o "|" \o ToString(n)
                   \o "|" \o result' \o "|" \o ToString(frame'.pc) \o "|" \o ToString(frame'.room)
                   \o "|" \o ToString(frame'.active) \o "|" \o ToString(frame'.limit))
Next == Step \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)
Bounds == /\ frame.pc \in 0..1 /\ frame.room \in 0..prior.room
          /\ frame.active \in 0..frame.limit /\ frame.limit \in 0..65535
Atomic == result # "Ok" => frame = prior
\* Unlike Bounds, this detects a silently omitted admission, release or limit write.
LaneAccounting ==
    IF scenario # "Lanes" \/ turn = 0 THEN TRUE
    ELSE LET op == Programs[scenario][turn][1]
             n == Programs[scenario][turn][2]
         IN /\ frame.pc = prior.pc /\ frame.room = prior.room
            /\ CASE op = "set_max_parallel_in_flight" ->
                       result = "Ok" /\ frame.limit = n /\ frame.active = prior.active
                 [] op = "add_parallel_in_flight" ->
                       /\ frame.limit = prior.limit
                       /\ IF n > 65535 - prior.active THEN result = "Overflow"
                          ELSE IF n > prior.limit - prior.active THEN result = "Limit"
                          ELSE result = "Ok" /\ frame.active = prior.active + n
                 [] OTHER -> /\ frame.limit = prior.limit
                             /\ IF n > prior.active THEN result = "Underflow"
                                ELSE result = "Ok" /\ frame.active + n = prior.active
Progress == <>Done
====
