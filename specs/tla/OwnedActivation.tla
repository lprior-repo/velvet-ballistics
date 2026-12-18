---- MODULE OwnedActivation ----
EXTENDS Naturals, Sequences, TLC

VARIABLES successor, pc, queue, active, journal, timer, liveQueueLimit, trace,
          slotValue, slotTaint, waitDeadline
state == <<queue, active, journal, timer, liveQueueLimit, trace,
           slotValue, slotTaint, waitDeadline>>
vars == <<successor, pc, state>>
AdmissionPrefix == <<"A","B","C","O">>
FirstDrive == <<"0","W","P">>
WaitDrive == <<"1","U">>
FirstJournal == AdmissionPrefix \o FirstDrive
Waiting == FirstJournal \o WaitDrive
StepBudgetPerTick == 1
PcCode(value) == IF value < 10 THEN "0" \o ToString(value) ELSE ToString(value)
RECURSIVE Code(_)
Code(es) == IF Len(es) = 0 THEN "" ELSE Head(es) \o Code(Tail(es))
Init == /\ successor \in BOOLEAN
        /\ pc = 1 /\ queue = 0 /\ active = 0 /\ journal = AdmissionPrefix
        /\ timer = 0 /\ liveQueueLimit = 0 /\ trace = "-"
        /\ slotValue = "-" /\ slotTaint = "-" /\ waitDeadline = 0
Emit(input, result, queued, activated, driven) ==
    /\ pc' = pc + 1
    /\ UNCHANGED successor
    /\ PrintT("VBROW:" \o (IF successor THEN "Finish|" ELSE "NoNext|") \o PcCode(pc) \o "|" \o input \o "|" \o result
        \o "|" \o ToString(queue') \o "|" \o ToString(active') \o "|" \o Code(journal')
        \o "|" \o ToString(timer') \o "|" \o ToString(liveQueueLimit') \o "|" \o trace'
        \o "|" \o slotValue' \o "|" \o slotTaint' \o "|" \o ToString(waitDeadline')
        \o "|" \o queued \o "|" \o activated \o "|" \o driven)
Refuse(input, reason) == UNCHANGED state /\ Emit(input, reason, "-", "-", "-")
SourceMissing == pc = 1 /\ Refuse("UnknownSource", "RunNotFound")
ClockMissing == pc = 2 /\ Refuse("NoClock", "WallClockUnavailable")
Enqueue == /\ pc = 3 /\ journal = AdmissionPrefix /\ queue = 0 /\ active = 0
           /\ queue' = 1
           /\ UNCHANGED <<active, journal, timer, liveQueueLimit, trace,
                            slotValue, slotTaint, waitDeadline>>
           /\ Emit("Activate", "Queued", "Q", "-", "-")
Duplicate == pc = 4 /\ queue = 1 /\ Refuse("Duplicate", "QueueCap")
ActivateTick == /\ pc = 5 /\ queue = 1 /\ active = 0 /\ journal = AdmissionPrefix
               /\ StepBudgetPerTick = 1
               /\ queue' = 0 /\ active' = 1 /\ liveQueueLimit' = 1
               /\ journal' = FirstJournal /\ trace' = "R0W"
               /\ slotValue' = "61000" /\ slotTaint' = "Clean"
               /\ timer' = 0 /\ waitDeadline' = 0
               /\ Emit("Tick", "Alive", "-", "A", "0WP")
AlreadyLive == pc = 6 /\ active = 1 /\ Refuse("Activate", "RunAlreadyExists")
WaitDriveTick == /\ pc = 7 /\ active = 1 /\ queue = 0
                /\ StepBudgetPerTick = 1
                /\ journal = FirstJournal
                /\ journal' = Waiting /\ trace' = "R0W1"
                /\ timer' = 1 /\ waitDeadline' = 61000
                /\ UNCHANGED <<queue, active, liveQueueLimit,
                               slotValue, slotTaint>>
                /\ Emit("Tick", "Alive", "-", "-", "1U")
Restart == /\ pc = 8 /\ active = 1 /\ timer = 1 /\ journal = Waiting
           /\ UNCHANGED <<journal, slotValue, slotTaint>>
           /\ queue' = 0 /\ active' = 0 /\ timer' = 0 /\ liveQueueLimit' = 0
           /\ trace' = "-" /\ waitDeadline' = 0
           /\ Emit("Restart", "Restarted", "-", "-", "-")
PrefixLimit == pc = 9 /\ Len(journal) > 5 /\ Refuse("Activate", "PrefixLimit")
RecoverProduct == pc = 10 /\ journal = Waiting /\ UNCHANGED state
                /\ Emit("RecoverProduct", IF successor THEN "Resumable" ELSE "PendingTimers", "-", "-", "-")
NoSuccessor == ~successor /\ journal = Waiting /\
               ((pc = 11 /\ Refuse("RecoverAndResume", "PendingTimers")) \/
                (pc = 12 /\ Refuse("Tick", "IdleAlive")))
RecoverAndResume == /\ successor /\ pc = 11 /\ journal = Waiting /\ queue = 0
                   /\ queue' = 1
                   /\ UNCHANGED <<active, journal, timer, liveQueueLimit, trace,
                                  slotValue, slotTaint, waitDeadline>>
                   /\ Emit("RecoverAndResume", "Resumed", "Q", "-", "-")
RecoveredTick == /\ pc = 12 /\ active = 0 /\ timer = 0
                 /\ journal = Waiting /\ queue = 1
                 /\ queue' = 0 /\ active' = 1 /\ liveQueueLimit' = 1
                 /\ timer' = 1 /\ waitDeadline' = 61000
                 /\ UNCHANGED <<journal, trace, slotValue, slotTaint>>
                 /\ Emit("Tick", "IdleAlive", "-", "-", "-")
Service == SourceMissing \/ ClockMissing \/ Enqueue \/ Duplicate \/ ActivateTick
          \/ AlreadyLive \/ WaitDriveTick \/ Restart \/ PrefixLimit
          \/ RecoverProduct \/ RecoverAndResume \/ RecoveredTick \/ NoSuccessor
Next == Service \/ (pc = 13 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
TypeOK == /\ pc \in 1..13 /\ queue \in 0..1 /\ active \in 0..1 /\ timer \in 0..1
          /\ liveQueueLimit \in 0..1 /\ journal \in {AdmissionPrefix, FirstJournal, Waiting}
          /\ trace \in {"-", "R0W", "R0W1"} /\ slotValue \in {"-", "61000"}
          /\ slotTaint \in {"-", "Clean"} /\ waitDeadline \in {0, 61000}
StateConstraint == Len(journal) <= 9
Refusal == (pc \in {1,2,4,6,9,10} \/ (~successor /\ pc \in {11,12})) => UNCHANGED state
RefusalPreservesState == [][Refusal]_state
ActivationSafety == /\ (queue = 1 <=> pc \in {4,5} \/ (successor /\ pc = 12))
                    /\ (active = 1 <=> pc \in {6,7,8} \/ (successor /\ pc = 13))
                    /\ (timer = 1 <=> pc = 8 \/ (successor /\ pc = 13))
                    /\ liveQueueLimit = active
                    /\ (trace = "R0W" <=> pc \in {6,7})
                    /\ (trace = "R0W1" <=> pc = 8)
                    /\ (trace = "-" <=> (pc \in 1..5) \/ pc \in 9..13)
                    /\ (journal = AdmissionPrefix <=> pc \in 1..5)
                    /\ (journal = FirstJournal <=> pc \in {6,7})
                    /\ (journal = Waiting <=> pc \in 8..13)
                    /\ (slotValue = "-" <=> (pc \in 1..5))
                    /\ (slotValue = "61000" <=> pc \in 6..13)
                    /\ slotTaint = IF (pc \in 1..5) THEN "-" ELSE "Clean"
                    /\ (waitDeadline = 61000 <=> timer = 1)
DriveCommitOrder == /\ (pc \in 1..5 => journal = AdmissionPrefix)
                    /\ (pc = 6 =>
                        /\ journal = FirstJournal
                        /\ active = 1
                        /\ slotValue = "61000"
                        /\ slotTaint = "Clean"
                        /\ waitDeadline = 0)
                    /\ (pc = 7 =>
                        /\ journal = FirstJournal
                        /\ slotValue = "61000"
                        /\ slotTaint = "Clean"
                        /\ waitDeadline = 0)
                    /\ (pc \in 8..13 =>
                        /\ journal = Waiting
                        /\ slotValue = "61000"
                        /\ slotTaint = "Clean"
                        /\ waitDeadline = IF timer = 1 THEN 61000 ELSE 0)
FiniteProgress == <> (pc = 13)
====
