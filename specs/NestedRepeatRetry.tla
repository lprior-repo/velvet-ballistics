---- MODULE NestedRepeatRetry ----
EXTENDS Integers, Sequences, FiniteSets, TLC

CONSTANTS OuterMax, InnerMax
ASSUME /\ OuterMax \in Nat \ {0}
       /\ InnerMax \in Nat \ {0}

VARIABLES outer, inner, pc, journal, executed, owner, offer, decision, quiet,
          handlerIndex, handlerPhase, handlerEvents, handlerOutcome
vars == <<outer, inner, pc, journal, executed, owner, offer, decision, quiet,
          handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>
control == <<outer, inner, pc>>

Cuts == {"Timer", "Issued"}
NoDecision == <<"None", -1, FALSE>>
FinalBound == 3 + OuterMax * (4 + 3 * InnerMax)
HandlerCases == {"owned", "abandoned", "unhandled", "foreign_handler", "foreign_backedge"}
HandlerInput(c) ==
    <<"RetryIssued", IF c = "abandoned" THEN "Abandoned" ELSE "CapacityFailure">> \o
    IF c = "unhandled" THEN <<"RunFailed", "RetryCheckpoint">>
    ELSE <<IF c = "foreign_handler" THEN "ForeignStart" ELSE "HandlerStart",
           "HandlerWrite", "HandlerSucceeded", "JoinStart", "JoinWrite", "JoinSucceeded",
           "CopyStart", "CopyWrite", "CopySucceeded",
           IF c = "foreign_backedge" THEN "ForeignCheck" ELSE "RepeatStart",
           "RepeatWrite", "Backedge", "BodyStart", "FreshTicket">>
HandlerPhases == {"Recording", "Cold", "Reopened", "Done"}
HandlerOutcomes == {"Pending", "Accepted", "Blocked"}
HandlerEdge ==
    [s \in {"Initial", "RetryIssued", "CapacityFailure", "HandlerStart", "HandlerWrite",
            "HandlerSucceeded", "JoinStart", "JoinWrite", "JoinSucceeded", "CopyStart",
            "CopyWrite", "CopySucceeded", "RepeatStart", "RepeatWrite", "Backedge", "BodyStart"} |->
      CASE s = "Initial" -> "RetryIssued"
        [] s = "RetryIssued" -> "CapacityFailure"
        [] s = "CapacityFailure" -> "HandlerStart"
        [] s = "HandlerStart" -> "HandlerWrite"
        [] s = "HandlerWrite" -> "HandlerSucceeded"
        [] s = "HandlerSucceeded" -> "JoinStart"
        [] s = "JoinStart" -> "JoinWrite"
        [] s = "JoinWrite" -> "JoinSucceeded"
        [] s = "JoinSucceeded" -> "CopyStart"
        [] s = "CopyStart" -> "CopyWrite"
        [] s = "CopyWrite" -> "CopySucceeded"
        [] s = "CopySucceeded" -> "RepeatStart"
        [] s = "RepeatStart" -> "RepeatWrite"
        [] s = "RepeatWrite" -> "Backedge"
        [] s = "Backedge" -> "BodyStart"
        [] s = "BodyStart" -> "FreshTicket"]
RECURSIVE ReplayHandler(_, _)
ReplayHandler(h, s) ==
    IF Len(h) = 0 THEN IF s = "FreshTicket" THEN "Accepted" ELSE "Blocked"
    ELSE IF s \notin DOMAIN HandlerEdge THEN "Blocked"
    ELSE IF HandlerEdge[s] # Head(h) THEN "Blocked"
    ELSE ReplayHandler(Tail(h), Head(h))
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
    /\ handlerIndex \in HandlerCases
    /\ handlerPhase = "Recording" /\ handlerEvents = <<>> /\ handlerOutcome = "Pending"

LiveAppend(tag, seq, attempt, next) ==
    /\ owner = "Live" /\ pc' = next
    /\ journal' = Append(journal, <<tag, seq, attempt>>)
    /\ decision' = NoDecision
    /\ UNCHANGED <<owner, offer, quiet, handlerIndex, handlerPhase, handlerEvents, handlerOutcome>>

Success(next, nextOuter, nextInner) ==
    /\ LiveAppend(pc, 0, 0, next)
    /\ executed' = executed + 1
    /\ outer' = nextOuter /\ inner' = nextInner

Drive == CASE pc = "StartOuter"  -> Success("StartInner", outer, inner)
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

FinalInvocation == outer = OuterMax /\ inner = InnerMax

Issue ==
    /\ pc = "Dispatch" /\ LiveAppend("Dispatch", executed, 1, "Pending")
    /\ UNCHANGED <<executed, outer, inner>>

Complete ==
    /\ ((pc = "Pending" /\ ~FinalInvocation) \/ pc = "Issued")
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
    /\ ~quiet /\ pc \in Cuts /\ owner = "Live"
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
    /\ pc = "Done"
    /\ UNCHANGED <<control, journal, executed, owner, offer, decision, quiet, handlerIndex>>
    /\ CASE handlerPhase = "Recording" ->
              LET input == HandlerInput(handlerIndex)
                  i == Len(handlerEvents) + 1
              IN /\ handlerEvents' = Append(handlerEvents, input[i])
                 /\ handlerPhase' = IF i = Len(input) THEN "Cold" ELSE "Recording"
                 /\ UNCHANGED handlerOutcome
         [] handlerPhase \in {"Cold", "Reopened"} ->
              /\ UNCHANGED handlerEvents
              /\ handlerOutcome' = ReplayHandler(handlerEvents, "Initial")
              /\ handlerPhase' = IF handlerPhase = "Cold" THEN "Reopened" ELSE "Done"
         [] OTHER -> FALSE

Service == Drive \/ Issue \/ Complete \/ Schedule \/ Reissue \/ Propose(0) \/ Decide
Halt == pc = "Done" /\ UNCHANGED vars
Next == Service \/ Crash \/ Propose(-1) \/ Propose(1) \/ StopFaults \/ Halt \/ HandlerStep
Spec == Init /\ [][Next]_vars /\ WF_vars(Service) /\ WF_vars(HandlerStep)

TypeOK ==
    /\ outer \in 1..OuterMax /\ inner \in 1..InnerMax /\ pc \in PCs
    /\ owner \in {"Live", "Cold", "Offered", "Refused"} /\ quiet \in BOOLEAN
    /\ executed \in -1..FinalBound /\ offer \in -1..(FinalBound + 1)
    /\ decision \in {NoDecision} \cup (Cuts \X (0..(FinalBound + 1)) \X BOOLEAN)
    /\ Len(journal) <= FinalBound + OuterMax * InnerMax + 2
    /\ \A i \in DOMAIN journal : journal[i] \in
           (ChargedTags \cup UnchargedTags) \X (0..FinalBound) \X (0..2)
    /\ handlerIndex \in HandlerCases /\ handlerPhase \in HandlerPhases
    /\ handlerOutcome \in HandlerOutcomes
    /\ Len(handlerEvents) <= Len(HandlerInput(handlerIndex))
    /\ handlerEvents = SubSeq(HandlerInput(handlerIndex), 1, Len(handlerEvents))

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

HandlerTraceInvariant ==
    /\ (handlerPhase \in {"Recording", "Cold"}) <=> (handlerOutcome = "Pending")
    /\ handlerPhase # "Recording" => handlerEvents = HandlerInput(handlerIndex)
    /\ (ReplayHandler(handlerEvents, "Initial") = "Accepted") <=>
         (handlerIndex = "owned" /\ Len(handlerEvents) = 16)
    /\ handlerOutcome # "Pending" =>
         (handlerOutcome = "Accepted" <=> handlerIndex = "owned")

ReopenIsStable ==
    [][handlerPhase = "Reopened" => UNCHANGED <<handlerEvents, handlerOutcome>>]_vars
HandlerCasesComplete == (<>quiet) => <> (handlerPhase = "Done")

RecoveryIsReadOnly ==
    [][(owner # "Live" \/ owner' # "Live") => UNCHANGED <<control, journal>>]_vars
JournalIsAppendOnly ==
    [][/\ Len(journal') >= Len(journal)
       /\ SubSeq(journal', 1, Len(journal)) = journal]_vars
CompletionAfterFaultsSubside == (<>quiet) => (<>[] (pc = "Done"))
RECURSIVE TicketRows(_)
TicketRows(h) ==
    IF Len(h) = 0 THEN <<>>
    ELSE LET row == Head(h)
             rest == TicketRows(Tail(h))
         IN IF row[1] \in {"Dispatch", "ResolveAndReissue"}
            THEN << <<row[2], row[3]>> >> \o rest
            ELSE rest
ExportOracle ==
    /\ pc = "Done" => PrintT(<<"NESTED_REPEAT_RETRY", "trace", TicketRows(journal), executed>>)
    /\ decision # NoDecision => PrintT(<<"NESTED_REPEAT_RETRY", "cut", decision,
                                        ColdCharge(journal)>>)
    /\ handlerPhase \in {"Reopened", "Done"} =>
         PrintT(<<"NESTED_REPEAT_RETRY", "handler", handlerIndex, handlerPhase,
                  handlerOutcome = "Accepted", handlerEvents>>)
====
