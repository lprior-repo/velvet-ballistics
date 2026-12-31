---- MODULE NestedRepeatRetry ----
EXTENDS Integers, Sequences, FiniteSets, TLC

CONSTANTS OuterMax, InnerMax, HandlerEventBound
ASSUME /\ OuterMax \in Nat \ {0}
       /\ InnerMax \in Nat \ {0}
       /\ HandlerEventBound = 16

VARIABLES outer, inner, pc, journal, executed, owner, offer, decision, quiet,
          handlerIndex, handlerPhase, handlerEvents, handlerOutcome
vars == <<outer, inner, pc, journal, executed, owner, offer, decision, quiet,
          handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>
control == <<outer, inner, pc>>

Cuts == {"Timer", "Issued"}
NoDecision == <<"None", -1, FALSE>>
FinalBound == 3 + OuterMax * (4 + 3 * InnerMax)
HandlerCases == {"owned", "abandoned", "unhandled", "foreign_handler", "foreign_backedge"}
Local == handlerIndex \in HandlerCases
TimerBatch == <<"Failure", "Schedule">>
IssueBatch == <<"Start", "Resolve", "Reissue">>
HandlerOutcomes == {"Pending", "Accepted", "Blocked"}
Route == [Handler |-> "Join", Join |-> "Copy", Copy |-> "Repeat", Repeat |-> "Body"]
OwnedHandlerTrace ==
    <<"RetryIssued", "CapacityFailure",
      "HandlerStart", "HandlerWrite", "HandlerSucceeded",
      "JoinStart", "JoinWrite", "JoinSucceeded",
      "CopyStart", "CopyWrite", "CopySucceeded",
      "RepeatStart", "RepeatWrite", "Backedge",
      "BodyStart", "FreshTicket">>
HandlerPhases == (DOMAIN Route) \cup {"Exhaust", "Fail", "Body", "Cold", "Reopened", "Done"}
ControlEffects(node) == <<node \o "Start", node \o "Write", IF node = "Repeat" THEN "Backedge" ELSE node \o "Succeeded">>
OwnsControl(node) ==
    /\ node \in DOMAIN Route
    /\ (node # "Handler" \/ handlerIndex # "foreign_handler")
    /\ (node # "Repeat" \/ handlerIndex # "foreign_backedge")
ControlReceipt(node) ==
    LET e == ControlEffects(node)
    IN CASE node = "Handler" /\ handlerIndex = "foreign_handler" -> [e EXCEPT ![1] = "ForeignStart"]
         [] node = "Repeat" /\ handlerIndex = "foreign_backedge" -> [e EXCEPT ![1] = "ForeignCheck"]
         [] OTHER -> e
HandlerBatch(node) == CASE node = "Exhaust" -> IF handlerIndex = "abandoned"
                                                    THEN <<"RetryIssued", "Abandoned", "RunCancelled">>
                                                    ELSE <<"RetryIssued", "CapacityFailure">>
                        [] node = "Fail" -> <<"RunFailed", "RetryCheckpoint">>
                        [] node = "Body" -> <<"BodyStart", "FreshTicket">>
                        [] OTHER -> ControlReceipt(node)
NextOwner(node) == CASE node = "Exhaust" -> IF handlerIndex = "abandoned" THEN "Cold"
                                                       ELSE IF handlerIndex = "unhandled" THEN "Fail" ELSE "Handler"
                     [] node \in {"Fail", "Body"} -> "Cold"
                     [] OTHER -> Route[node]
RECURSIVE ReplayHandler(_, _, _)
ReplayHandler(h, target, charge) ==
    IF target = "Body" THEN
        IF h = <<"BodyStart", "FreshTicket">> /\ charge = Cardinality(DOMAIN Route) THEN "Accepted" ELSE "Blocked"
    ELSE IF ~OwnsControl(target) THEN "Blocked"
    ELSE IF Len(h) < 3 \/ SubSeq(h,1,3) # ControlEffects(target) THEN "Blocked"
    ELSE ReplayHandler(SubSeq(h,4,Len(h)), Route[target], charge + 1)
ReplayOutcome(h) ==
    IF Len(h) < 2 \/ SubSeq(h,1,2) # <<"RetryIssued", "CapacityFailure">> THEN "Blocked"
    ELSE ReplayHandler(SubSeq(h,3,Len(h)), "Handler", 0)
ChargedTags == {"StartOuter", "StartInner", "DoComplete", "CopyInner",
                "CheckInner", "FinishInner", "CopyOuter", "CheckOuter",
                "FinishOuter", "FinishRun"}
UnchargedTags == {"Dispatch", "TimeoutAndSchedule", "ResolveAndReissue"}
PCs == {"Dispatch", "Pending", "Done"} \cup Cuts \cup
       (ChargedTags \ {"DoComplete"})

Init ==
    /\ outer = 1 /\ inner = 1 /\ pc = "StartOuter"
    /\ journal = <<>> /\ executed = 0
    /\ owner = "Live" /\ offer = -1 /\ decision = NoDecision /\ quiet = FALSE
    /\ handlerIndex \in HandlerCases \cup {"charges"}
    /\ handlerPhase = "Exhaust" /\ handlerEvents = <<>> /\ handlerOutcome = "Pending"

Batch(tag) == CASE tag = "TimeoutAndSchedule" -> TimerBatch
                [] tag = "ResolveAndReissue" -> IssueBatch
                [] OTHER -> <<tag>>

LiveAppend(tag, seq, attempt, next) ==
    /\ owner = "Live" /\ pc' = next
    /\ journal' = Append(journal, <<tag, seq, attempt, Batch(tag)>>)
    /\ decision' = NoDecision
    /\ UNCHANGED <<owner, offer, quiet, handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>

Success(next, nextOuter, nextInner) ==
    /\ LiveAppend(pc, 0, 0, next)
    /\ executed' = executed + 1
    /\ outer' = nextOuter /\ inner' = nextInner

Drive == CASE pc = "StartOuter"  -> Success(IF Local THEN "Dispatch" ELSE "StartInner", outer, inner)
           [] pc = "StartInner"  -> Success("Dispatch", outer, 1)
           [] pc = "CopyInner"   -> Success("CheckInner", outer, inner)
           [] pc = "CheckInner"  -> IF inner = InnerMax
                                    THEN Success("FinishInner", outer, inner)
                                    ELSE Success("Dispatch", outer, inner + 1)
           [] pc = "FinishInner" -> Success("CopyOuter", outer, inner)
           [] pc = "CopyOuter"   -> Success("CheckOuter", outer, inner)
           [] pc = "CheckOuter"  -> IF outer = OuterMax
                                    THEN Success("FinishOuter", outer, inner)
                                    ELSE Success("StartInner", outer + 1, inner)
           [] pc = "FinishOuter" -> Success("FinishRun", outer, inner)
           [] pc = "FinishRun"   -> Success("Done", outer, inner)
           [] OTHER -> FALSE

FinalInvocation == Local \/ (outer = OuterMax /\ inner = InnerMax)

FirstAttempt == 1
Issue ==
    /\ pc = "Dispatch" /\ LiveAppend("Dispatch", executed, FirstAttempt, "Pending")
    /\ UNCHANGED <<executed, outer, inner>>

Complete ==
    /\ ((pc = "Pending" /\ ~FinalInvocation) \/ (pc = "Issued" /\ ~Local))
    /\ LiveAppend("DoComplete", 0, 0, "CopyInner")
    /\ executed' = executed + 1
    /\ UNCHANGED <<outer, inner>>

Schedule ==
    /\ pc = "Pending" /\ FinalInvocation
    /\ LiveAppend("TimeoutAndSchedule", 0, 0, "Timer")
    /\ UNCHANGED <<executed, outer, inner>>

Reissue ==
    /\ pc = "Timer" /\ LiveAppend("ResolveAndReissue", executed, 2, "Issued")
    /\ UNCHANGED <<executed, outer, inner>>

Positions(h, tags) == {i \in DOMAIN h : h[i][1] \in tags}
ColdCharge(h) == Cardinality(Positions(h, ChargedTags))

Crash ==
    /\ ~Local /\ ~quiet /\ pc \in Cuts /\ owner = "Live"
    /\ owner' = "Cold" /\ executed' = -1 /\ decision' = NoDecision
    /\ UNCHANGED <<control, journal, offer, quiet, handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>

CheckpointCharge(h) ==
    LET issues == Positions(h, {"Dispatch"})
        last == CHOOSE i \in issues : \A j \in issues : j <= i
    IN h[last][2]

Propose(delta) ==
    /\ owner \in {"Cold", "Refused"} /\ (delta = 0 \/ ~quiet)
    /\ owner' = "Offered" /\ offer' = CheckpointCharge(journal) + delta
    /\ decision' = NoDecision
    /\ UNCHANGED <<control, journal, executed, quiet, handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>

Decide ==
    LET accept == (offer = ColdCharge(journal))
    IN /\ owner = "Offered"
       /\ owner' = IF accept THEN "Live" ELSE "Refused"
       /\ executed' = IF accept THEN offer ELSE -1
       /\ decision' = <<pc, offer, accept>> /\ offer' = -1
       /\ UNCHANGED <<control, journal, quiet, handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>

StopFaults == ~quiet /\ quiet' = TRUE /\ UNCHANGED <<control, journal,
    executed, owner, offer, decision, handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>

HandlerStep ==
    /\ Local /\ pc = "Issued" /\ owner = "Live"
    /\ UNCHANGED <<control, journal, executed, owner, offer, decision, quiet, handlerIndex>>
    /\ CASE handlerPhase = "Exhaust" ->
              /\ handlerEvents' = handlerEvents \o HandlerBatch(handlerPhase)
              /\ handlerPhase' = NextOwner(handlerPhase)
              /\ UNCHANGED handlerOutcome
         [] handlerPhase = "Fail" ->
              /\ handlerEvents' = handlerEvents \o HandlerBatch(handlerPhase)
              /\ handlerPhase' = "Cold"
              /\ UNCHANGED handlerOutcome
         [] handlerPhase = "Body" ->
              /\ handlerEvents' = handlerEvents \o HandlerBatch(handlerPhase)
              /\ handlerPhase' = "Cold"
              /\ UNCHANGED handlerOutcome
         [] handlerPhase \in DOMAIN Route ->
              /\ handlerEvents' = handlerEvents \o
                   IF OwnsControl(handlerPhase)
                   THEN ControlEffects(handlerPhase)
                   ELSE <<Head(ControlReceipt(handlerPhase))>>
              /\ handlerPhase' = IF OwnsControl(handlerPhase)
                                  THEN Route[handlerPhase] ELSE "Cold"
              /\ UNCHANGED handlerOutcome
         [] handlerPhase \in {"Cold", "Reopened"} ->
              /\ UNCHANGED handlerEvents
              /\ handlerOutcome' = ReplayOutcome(handlerEvents)
              /\ handlerPhase' = IF handlerPhase = "Cold" THEN "Reopened" ELSE "Done"
         [] OTHER -> FALSE

Service == Drive \/ Issue \/ Complete \/ Schedule \/ Reissue \/ Propose(0) \/ Decide
Halt == (pc = "Done" \/ handlerPhase = "Done") /\ UNCHANGED vars
Next == Service \/ Crash \/ Propose(-1) \/ Propose(1) \/ StopFaults \/ Halt \/ HandlerStep
Spec == Init /\ [][Next]_vars /\ WF_vars(Service) /\ WF_vars(HandlerStep)

TypeOK ==
    /\ outer \in 1..OuterMax /\ inner \in 1..InnerMax /\ pc \in PCs
    /\ owner \in {"Live", "Cold", "Offered", "Refused"} /\ quiet \in BOOLEAN
    /\ executed \in -1..FinalBound /\ offer \in -1..(FinalBound + 1)
    /\ decision \in {NoDecision} \cup (Cuts \X (0..(FinalBound + 1)) \X BOOLEAN)
    /\ Len(journal) <= FinalBound + OuterMax * InnerMax + 2
    /\ \A i \in DOMAIN journal :
           /\ <<journal[i][1],journal[i][2],journal[i][3]>> \in
               (ChargedTags \cup UnchargedTags) \X (0..FinalBound) \X (0..2)
           /\ journal[i][4] = Batch(journal[i][1])
    /\ handlerIndex \in HandlerCases \cup {"charges"} /\ handlerPhase \in HandlerPhases
    /\ handlerOutcome \in HandlerOutcomes
    /\ Len(OwnedHandlerTrace) = HandlerEventBound
    /\ Len(handlerEvents) <= HandlerEventBound

ExactCharge ==
    /\ executed = (IF owner = "Live" THEN ColdCharge(journal) ELSE -1)
    /\ \A i \in Positions(journal, {"Dispatch", "ResolveAndReissue"}) :
           journal[i][2] = ColdCharge(SubSeq(journal, 1, i - 1))

CutAuthority ==
    /\ owner # "Live" => pc \in Cuts
    /\ pc = "Timer" => journal[Len(journal)][1] = "TimeoutAndSchedule"
    /\ pc = "Issued" => journal[Len(journal)][1] = "ResolveAndReissue"
    /\ decision # NoDecision =>
         /\ decision[1] = pc
         /\ (decision[3] <=> decision[2] = ColdCharge(journal))
         /\ owner = (IF decision[3] THEN "Live" ELSE "Refused")

FinishOnce ==
    /\ Cardinality(Positions(journal, {"FinishRun"})) <= 1
    /\ pc = "Done" => Cardinality(Positions(journal, {"FinishRun"})) = 1

FinalRetryCompletesOnce ==
    pc = "Done" =>
        LET retries == Positions(journal, {"ResolveAndReissue"})
            lastRetry == CHOOSE i \in retries : \A j \in retries : j <= i
            completions == {i \in Positions(journal, {"DoComplete"}) : i > lastRetry}
            reruns == {i \in Positions(journal, {"Dispatch"}) : i > lastRetry}
        IN /\ Cardinality(retries) = 1
           /\ Cardinality(completions) = 1
           /\ Cardinality(reruns) = 0

RECURSIVE TicketRows(_, _)
TicketRows(h,fence) ==
    IF Len(h) = 0 THEN <<>>
    ELSE LET row == Head(h)
         IN IF row[1] \in {"Dispatch", "ResolveAndReissue"}
            THEN << <<row[2], row[3], fence+1>> >> \o TicketRows(Tail(h),fence+1)
            ELSE TicketRows(Tail(h),fence)
HandlerTraceInvariant ==
    /\ (handlerPhase \in {"Reopened", "Done"}) <=> (handlerOutcome # "Pending")
    /\ Local /\ handlerPhase # "Exhaust" =>
           /\ pc = "Issued" /\ executed = 1
           /\ TicketRows(journal,0) = << <<1,1,1>>, <<1,2,2>> >>
    /\ (ReplayOutcome(handlerEvents) = "Accepted") <=>
         (handlerIndex = "owned" /\ handlerEvents = OwnedHandlerTrace)
    /\ handlerOutcome # "Pending" => (handlerOutcome = "Accepted" <=> handlerIndex = "owned")

\* The backedge starts a new invocation. Only the fence continues across it.
HandlerTicket == <<executed + Cardinality(DOMAIN Route), FirstAttempt, Len(TicketRows(journal,0)) + 1>>
HandlerAuthority ==
    /\ handlerOutcome = "Accepted" =>
           /\ handlerIndex = "owned"
           /\ handlerEvents = OwnedHandlerTrace
           /\ handlerEvents[2] = "CapacityFailure"
           /\ handlerEvents[5] = "HandlerSucceeded"
           /\ handlerEvents[14] = "Backedge"
           /\ handlerEvents[16] = "FreshTicket"
           /\ HandlerTicket = <<5, 1, 3>>
    /\ handlerPhase = "Done" /\ handlerIndex \in (HandlerCases \ {"owned"}) =>
           /\ handlerOutcome = "Blocked"
           /\ ~("FreshTicket" \in {handlerEvents[i] : i \in DOMAIN handlerEvents})
    /\ handlerPhase = "Done" /\ handlerIndex = "abandoned" =>
           handlerEvents = <<"RetryIssued", "Abandoned", "RunCancelled">>
    /\ handlerPhase = "Done" /\ handlerIndex = "foreign_handler" =>
           handlerEvents = <<"RetryIssued", "CapacityFailure", "ForeignStart">>
    /\ handlerPhase = "Done" /\ handlerIndex = "foreign_backedge" =>
           handlerEvents = <<"RetryIssued", "CapacityFailure",
                             "HandlerStart", "HandlerWrite", "HandlerSucceeded",
                             "JoinStart", "JoinWrite", "JoinSucceeded",
                             "CopyStart", "CopyWrite", "CopySucceeded", "ForeignCheck">>
    /\ handlerPhase = "Done" /\ handlerIndex = "unhandled" =>
           /\ handlerEvents = <<"RetryIssued", "CapacityFailure", "RunFailed", "RetryCheckpoint">>

ReopenIsStable ==
    [][handlerPhase = "Reopened" => UNCHANGED <<handlerEvents, handlerOutcome>>]_vars
HandlerRecoveryIsReadOnly ==
    [][(handlerPhase = "Cold" \/ handlerPhase = "Reopened") => UNCHANGED <<handlerEvents, journal>>]_vars
HandlerCasesComplete == Local => <> (handlerPhase = "Done")

RecoveryIsReadOnly ==
    [][(owner # "Live" \/ owner' # "Live") => UNCHANGED <<control, journal>>]_vars
JournalIsAppendOnly ==
    [][/\ Len(journal') >= Len(journal)
       /\ SubSeq(journal', 1, Len(journal)) = journal]_vars
CompletionAfterFaultsSubside == (~Local /\ <>quiet) => (<>[] (pc = "Done"))
ExportOracle ==
    /\ pc \in Cuts => PrintT(<<"NESTED_REPEAT_RETRY", "batch", pc, journal[Len(journal)][4]>>)
    /\ pc = "Done" => PrintT(<<"NESTED_REPEAT_RETRY", "trace", TicketRows(journal,0), executed>>)
    /\ decision # NoDecision => PrintT(<<"NESTED_REPEAT_RETRY", "cut", decision,
                                        ColdCharge(journal)>>)
    /\ handlerPhase \in {"Reopened", "Done"} =>
         PrintT(<<"NESTED_REPEAT_RETRY", "handler", handlerIndex, handlerPhase,
                  handlerOutcome = "Accepted", handlerEvents, TicketRows(journal,0),
                  IF Len(handlerEvents) = HandlerEventBound THEN HandlerTicket ELSE <<>>>>)
====
