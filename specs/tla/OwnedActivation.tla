---- MODULE OwnedActivation ----
EXTENDS Naturals, Sequences, TLC

VARIABLES pc, queue, active, journal, timer, liveQueueLimit, trace
state == <<queue, active, journal, timer, liveQueueLimit, trace>>
vars == <<pc, state>>
Header == <<"A","B","C","O">>
Drive == <<"0","W","P","1","U">>
Waiting == Header \o Drive
RECURSIVE Code(_)
Code(es) == IF Len(es) = 0 THEN "" ELSE Head(es) \o Code(Tail(es))
Init == /\ pc = 1 /\ queue = 0 /\ active = 0 /\ journal = Header
        /\ timer = 0 /\ liveQueueLimit = 0 /\ trace = "-"
Emit(input, result) ==
    /\ pc' = pc + 1
    /\ PrintT("VBROW:" \o ToString(pc) \o "|" \o input \o "|" \o result
        \o "|" \o ToString(queue') \o "|" \o ToString(active') \o "|" \o Code(journal')
        \o "|" \o ToString(timer') \o "|" \o ToString(liveQueueLimit') \o "|" \o trace')
Refuse(input, reason) == UNCHANGED state /\ Emit(input, reason)
SourceMissing == pc = 1 /\ Refuse("UnknownSource", "RunNotFound")
ClockMissing == pc = 2 /\ Refuse("NoClock", "WallClockUnavailable")
Enqueue == /\ pc = 3 /\ journal = Header /\ queue = 0 /\ active = 0
           /\ queue' = 1 /\ UNCHANGED <<active, journal, timer, liveQueueLimit, trace>>
           /\ Emit("Activate", "Queued")
Duplicate == pc = 4 /\ queue = 1 /\ Refuse("Duplicate", "QueueCap")
Activate == /\ pc = 5 /\ queue = 1 /\ journal = Header
            /\ queue' = 0 /\ active' = 1 /\ liveQueueLimit' = 1 /\ timer' = 1
            /\ journal' = journal \o Drive /\ trace' = "R0W1"
            /\ Emit("Tick", "Alive")
AlreadyLive == pc = 6 /\ active = 1 /\ Refuse("Activate", "RunAlreadyExists")
IdleTick == pc = 7 /\ queue = 0 /\ UNCHANGED state /\ Emit("Tick", "Alive")
Restart == /\ pc = 8 /\ active = 1 /\ UNCHANGED journal
           /\ queue' = 0 /\ active' = 0 /\ timer' = 0 /\ liveQueueLimit' = 0 /\ trace' = "-"
           /\ Emit("Restart", "Restarted")
PrefixLimit == pc = 9 /\ Len(journal) > 5 /\ Refuse("Activate", "PrefixLimit")
Service == SourceMissing \/ ClockMissing \/ Enqueue \/ Duplicate \/ Activate \/ AlreadyLive \/ IdleTick \/ Restart \/ PrefixLimit
Next == Service \/ (pc = 10 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
TypeOK == /\ pc \in 1..10 /\ queue \in 0..1 /\ active \in 0..1 /\ timer \in 0..1
          /\ liveQueueLimit \in 0..1 /\ journal \in {Header, Waiting} /\ trace \in {"-", "R0W1"}
StateConstraint == Len(journal) <= 9
Refusal == pc \in {1,2,4,6,9} => UNCHANGED state
RefusalPreservesState == [][Refusal]_vars
ActivationSafety == /\ (queue = 1 <=> pc \in {4,5}) /\ (active = 1 <=> pc \in 6..8)
                    /\ timer = active /\ liveQueueLimit = active /\ (trace = "R0W1" <=> active = 1)
                    /\ (journal = Waiting <=> pc > 5)
FiniteProgress == <> (pc = 10)
====
