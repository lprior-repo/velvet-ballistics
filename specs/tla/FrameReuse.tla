---- MODULE FrameReuse ----
EXTENDS Naturals, Sequences, TLC

NewCases == {"CleanReuse", "NewBadFirst", "NewPrecedence", "NewZeroSlots", "NewZeroSteps"}
ReinitCases == {"ReinitBadFirst", "ReinitPrecedence", "ReinitSlotMismatch", "ReinitStepMismatch", "ReinitZeroSteps"}
Cases == NewCases \cup {"DirtyReuse", "ReinitZeroSlots"} \cup ReinitCases

Ops == [
    CleanReuse |-> << <<"new", 11, 1, 3, 2>>, <<"reinitialize", 12, 2, 3, 2>> >>,
    DirtyReuse |-> << <<"reinitialize", 22, 1, 3, 2>> >>,
    NewBadFirst |-> << <<"new", 13, 3, 3, 2>> >>,
    NewPrecedence |-> << <<"new", 14, 5, 0, 9>> >>,
    NewZeroSlots |-> << <<"new", 15, 1, 2, 0>> >>,
    NewZeroSteps |-> << <<"new", 16, 0, 0, 2>> >>,
    ReinitBadFirst |-> << <<"reinitialize", 23, 3, 3, 2>> >>,
    ReinitPrecedence |-> << <<"reinitialize", 24, 5, 0, 9>>,
                           <<"reinitialize", 24, 4, 4, 9>>,
                           <<"reinitialize", 24, 0, 4, 2>>,
                           <<"reinitialize", 24, 0, 3, 9>> >>,
    ReinitSlotMismatch |-> << <<"reinitialize", 25, 0, 3, 9>> >>,
    ReinitStepMismatch |-> << <<"reinitialize", 26, 0, 4, 2>> >>,
    ReinitZeroSlots |-> << <<"reinitialize", 27, 1, 2, 0>> >>,
    ReinitZeroSteps |-> << <<"reinitialize", 28, 5, 0, 2>> >>
]

VARIABLES scenario, turn, frame, prior, result, last_method
vars == <<scenario, turn, frame, prior, result, last_method>>

EmptyFrame == [present |-> FALSE, run_id |-> 0, pc |-> 0, executed |-> 0,
               step_count |-> 0, slot_count |-> 0, max_parallel |-> 0,
               parallel |-> 0, states |-> <<>>, cells |-> <<>>, identity |-> "None"]
CleanFrame == [present |-> TRUE, run_id |-> 7, pc |-> 0, executed |-> 0,
               step_count |-> 3, slot_count |-> 2, max_parallel |-> 65535,
               parallel |-> 0, states |-> <<"Pending", "Pending", "Pending">>,
               cells |-> <<"empty", "empty">>, identity |-> "Pooled"]
DirtyFrame == [present |-> TRUE, run_id |-> 7, pc |-> 2, executed |-> 7,
               step_count |-> 3, slot_count |-> 2, max_parallel |-> 9,
               parallel |-> 2, states |-> <<"Succeeded", "Failed", "Cancelled">>,
               cells |-> <<"i64_41_Secret", "bool_false_Random">>, identity |-> "Pooled"]
ZeroSlotFrame == [present |-> TRUE, run_id |-> 8, pc |-> 0, executed |-> 4,
                  step_count |-> 2, slot_count |-> 0, max_parallel |-> 9,
                  parallel |-> 2, states |-> <<"Running", "Pending">>,
                  cells |-> <<>>, identity |-> "Pooled"]

InitialFrame(s) == CASE s = "CleanReuse" -> EmptyFrame
                     [] s = "DirtyReuse" \/ s \in ReinitCases -> DirtyFrame
                     [] s = "ReinitZeroSlots" -> ZeroSlotFrame
                     [] OTHER -> EmptyFrame

PendingStates(n) == [i \in 1..n |-> "Pending"]
EmptyCells(n) == [i \in 1..n |-> "empty"]

Verdict(op) == IF op[4] = 0 THEN "ZeroSteps"
               ELSE IF op[3] >= op[4] THEN "InvalidPC_" \o ToString(op[3])
               ELSE IF op[1] = "reinitialize" /\ (frame.step_count # op[4] \/ frame.slot_count # op[5])
                    THEN "DimensionMismatch" ELSE "Ok"

NewFrame(op) == [present |-> TRUE, run_id |-> op[2], pc |-> op[3], executed |-> 0,
                 step_count |-> op[4], slot_count |-> op[5], max_parallel |-> 65535,
                 parallel |-> 0, states |-> PendingStates(op[4]), cells |-> EmptyCells(op[5]),
                 identity |-> "Fresh"]

ReinitializedFrame(op) == [frame EXCEPT !.run_id = op[2], !.pc = op[3], !.executed = 0,
                           !.max_parallel = 65535, !.parallel = 0,
                           !.states = PendingStates(op[4]), !.cells = EmptyCells(op[5])]

Apply(op, verdict) == IF verdict # "Ok" THEN frame
                      ELSE IF op[1] = "new" THEN NewFrame(op)
                           ELSE ReinitializedFrame(op)

Join(s) == CASE Len(s) = 0 -> "-"
             [] Len(s) = 1 -> s[1]
             [] Len(s) = 2 -> s[1] \o "," \o s[2]
             [] Len(s) = 3 -> s[1] \o "," \o s[2] \o "," \o s[3]

Init == /\ scenario \in Cases
        /\ turn = 0
        /\ frame = InitialFrame(scenario)
        /\ prior = frame
        /\ result = "Init"
        /\ last_method = "none"

Complete == turn = Len(Ops[scenario])

Step == /\ ~Complete
        /\ LET op == Ops[scenario][turn + 1]
               verdict == Verdict(op)
               nextFrame == Apply(op, verdict)
           IN /\ turn' = turn + 1
              /\ prior' = frame
              /\ frame' = nextFrame
              /\ result' = verdict
              /\ last_method' = op[1]
              /\ PrintT("VBROW:" \o scenario \o "|" \o ToString(turn') \o "|" \o op[1]
                    \o "|" \o ToString(op[2]) \o "|" \o ToString(op[3])
                    \o "|" \o ToString(op[4]) \o "|" \o ToString(op[5])
                    \o "|" \o verdict \o "|" \o (IF nextFrame.present THEN "TRUE" ELSE "FALSE")
                    \o "|" \o ToString(nextFrame.run_id) \o "|" \o ToString(nextFrame.pc)
                    \o "|" \o ToString(nextFrame.executed) \o "|" \o ToString(nextFrame.step_count)
                    \o "|" \o ToString(nextFrame.slot_count) \o "|" \o ToString(nextFrame.max_parallel)
                    \o "|" \o ToString(nextFrame.parallel) \o "|" \o Join(nextFrame.states)
                    \o "|" \o Join(nextFrame.cells) \o "|" \o nextFrame.identity)
              /\ UNCHANGED scenario

Next == Step \/ (Complete /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)

FrameOK(f) == /\ f.present \in BOOLEAN
              /\ f.run_id \in 0..30
              /\ f.pc \in 0..5
              /\ f.executed \in 0..7
              /\ f.step_count \in 0..4
              /\ f.slot_count \in 0..9
              /\ f.max_parallel \in {0, 9, 65535}
              /\ f.parallel \in 0..2
              /\ f.states \in Seq({"Pending", "Running", "Succeeded", "Failed", "Cancelled"})
              /\ Len(f.states) <= 3
              /\ f.cells \in Seq({"empty", "i64_41_Secret", "bool_false_Random"})
              /\ Len(f.cells) <= 2
              /\ f.identity \in {"None", "Fresh", "Pooled"}

TypeOK == /\ scenario \in Cases
          /\ turn \in 0..Len(Ops[scenario])
          /\ FrameOK(frame)
          /\ FrameOK(prior)
          /\ result \in {"Init", "Ok", "ZeroSteps", "DimensionMismatch", "InvalidPC_3", "InvalidPC_4", "InvalidPC_5"}
          /\ last_method \in {"none", "new", "reinitialize"}

RefusalIsAtomic == result \notin {"Init", "Ok"} => frame = prior
ReusePreservesIdentity == last_method = "reinitialize" /\ result = "Ok" =>
                          frame.identity = prior.identity
Ready == result = "Ok" => /\ frame.present /\ frame.pc < frame.step_count
                          /\ Len(frame.states) = frame.step_count /\ Len(frame.cells) = frame.slot_count
                          /\ frame.states = PendingStates(frame.step_count) /\ frame.cells = EmptyCells(frame.slot_count)
                          /\ frame.executed = 0 /\ frame.parallel = 0 /\ frame.max_parallel = 65535
NewAllocationSucceeds == last_method = "new" /\ result = "Ok" => frame.identity = "Fresh"
Progress == <>Complete
====
