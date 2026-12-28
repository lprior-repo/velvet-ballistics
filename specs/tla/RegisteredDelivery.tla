---- MODULE RegisteredDelivery ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANT MaxCommands

VARIABLES authority, receipt, pending, journal, state, outcome, commands, phase, effects, queue
vars == <<authority, receipt, pending, journal, state, outcome, commands, phase, effects, queue>>

Authorities == {"Current", "StaleAttempt", "StaleFence", "MissingRun"}
Receipts == {"Valid", "Wrong", "Missing"}
States == {"Pending", "Finished"}
Outcomes == {"None", "Accepted", "StaleAttempt", "StaleFencingToken", "RunNotFound",
             "InvalidActionCompletion", "ReceiptMissing"}
RecordKinds == {"PolicyDecision", "ActionCompletedEnvelope", "StepStarted", "StepSucceeded", "RunFinished", "ActionAbandoned", "RunCancelled"}
CompletionRecords == <<"ActionCompletedEnvelope", "StepStarted", "StepSucceeded", "RunFinished">>
RECURSIVE RecordCode(_)
RecordCode(events) == CASE Len(events) = 0 -> "-"
                       [] Len(events) = 1 -> Head(events)
                       [] OTHER -> Head(events) \o "," \o RecordCode(Tail(events))
CompletionCode == RecordCode(CompletionRecords)

Emit(op, auth, receiptKind, result, offered, written) ==
    PrintT("VBROW:" \o op \o "|" \o auth \o "|" \o receiptKind \o "|"
        \o result \o "|" \o offered \o "|" \o written
        \o "|" \o (IF pending' THEN "1" ELSE "0") \o "|" \o state'
        \o "|" \o RecordCode(journal'))

\* The server decided and wrote the decision, and then the effect did not happen: the
\* target refused it, or the process died first. From the journal nobody can tell, so
\* after a restart the action is only looked up, never done, and somebody has to end
\* the run, which writes the ticket off.
LostFrom == 100
Lost == <<"Decided", "Reopen", "Recover", "Restore", "Missing", "Barred", "Reopen", "Recover", "Restore",
          "Missing", "Barred", "Cancel">>

Init ==
    /\ authority \in Authorities
    /\ receipt \in Receipts
    /\ pending = TRUE
    /\ journal = <<>>
    /\ state = "Pending"
    /\ outcome = "None"
    /\ commands = 0
    /\ phase \in {0, 1, LostFrom + 1} /\ effects = 0 /\ queue = 0
    /\ (phase # 0 => authority = "Current" /\ receipt = "Missing")

RegisteredCompletion ==
    /\ state = "Pending"
    /\ pending
    /\ receipt \in {"Valid", "Wrong"}
    /\ commands < MaxCommands
    /\ LET accepted == authority = "Current" /\ receipt = "Valid"
           result == IF authority = "StaleAttempt" THEN "StaleAttempt"
                     ELSE IF authority = "StaleFence" THEN "StaleFencingToken"
                     ELSE IF authority = "MissingRun" THEN "RunNotFound"
                     ELSE IF receipt = "Wrong" THEN "InvalidActionCompletion" ELSE "Ok"
           offered == IF accepted THEN CompletionCode ELSE "-"
           nextState == IF accepted THEN "Finished" ELSE state
           nextPending == IF accepted THEN FALSE ELSE pending
           nextOutcome == IF accepted THEN "Accepted"
                          ELSE IF authority = "StaleAttempt" THEN "StaleAttempt"
                          ELSE IF authority = "StaleFence" THEN "StaleFencingToken"
                          ELSE IF authority = "MissingRun" THEN "RunNotFound"
                          ELSE "InvalidActionCompletion"
       IN /\ pending' = nextPending
          /\ journal' = IF accepted THEN CompletionRecords ELSE journal
          /\ state' = nextState
          /\ outcome' = nextOutcome
          /\ commands' = commands + 1
          /\ UNCHANGED <<authority, receipt>>
          /\ Emit("Registered", authority, receipt, result, offered, offered)

ReconcileMissingReceipt ==
    /\ state = "Pending"
    /\ pending
    /\ receipt = "Missing"
    /\ commands < MaxCommands
    /\ LET result == IF authority = "StaleAttempt" THEN "StaleAttempt"
                     ELSE IF authority = "StaleFence" THEN "StaleFencingToken"
                     ELSE IF authority = "MissingRun" THEN "RunNotFound"
                     ELSE "ReceiptMissing"
       IN /\ pending' = pending
          /\ journal' = journal
          /\ state' = state
          /\ outcome' = result
          /\ commands' = commands + 1
          /\ UNCHANGED <<authority, receipt>>
          /\ Emit("Reconcile", authority, "Missing", result, "-", "-")

LegacyCompletion ==
    /\ commands < MaxCommands
    /\ state = "Pending"
    /\ pending
    /\ pending' = pending
    /\ journal' = journal
    /\ state' = state
    /\ outcome' = IF authority = "MissingRun" THEN "RunNotFound" ELSE "InvalidActionCompletion"
    /\ commands' = commands + 1
    /\ UNCHANGED <<authority, receipt>>
    /\ Emit("Legacy", authority, "N/A", outcome', "-", "-")

DuplicateCompletion ==
    /\ state = "Finished"
    /\ ~pending
    /\ commands < MaxCommands
    /\ pending' = pending
    /\ journal' = journal
    /\ state' = state
    /\ outcome' = "RunNotFound"
    /\ commands' = commands + 1
    /\ UNCHANGED <<authority, receipt>>
    /\ Emit("Duplicate", authority, receipt, "RunNotFound", "-", "-")

Cuts == <<"Execute", "Reopen", "Recover", "Reopen", "Recover", "Restore",
          "Reopen", "Recover", "Restore", "Reconcile",
          "Reopen", "Recover", "Restore", "Reconcile", "Commit">>
ColdService ==
    /\ phase \in DOMAIN Cuts
    /\ LET op == Cuts[phase] IN
        /\ phase' = phase + 1
        /\ UNCHANGED authority
        /\ effects' = IF op = "Execute" THEN effects + 1 ELSE effects
        /\ receipt' = IF op = "Execute" THEN "Valid" ELSE receipt
        /\ queue' = IF op \in {"Execute", "Recover", "Reconcile"} THEN 1 ELSE 0
        /\ pending' = CASE op \in {"Reopen", "Commit"} -> FALSE
                       [] op = "Restore" -> TRUE
                       [] OTHER -> pending
        /\ journal' = CASE op = "Execute" -> Append(journal, "PolicyDecision")
                       [] op = "Commit" -> journal \o CompletionRecords
                       [] OTHER -> journal
        /\ state' = IF op = "Commit" THEN "Finished" ELSE state
        /\ outcome' = IF op = "Commit" THEN "Accepted" ELSE outcome
        /\ commands' = CASE op = "Reopen" -> 0
                        [] op \in {"Restore", "Commit"} -> commands + 1
                        [] OTHER -> commands
        /\ PrintT("VBROW:Cold|" \o (IF phase < 10 THEN "0" ELSE "") \o ToString(phase) \o "|" \o op \o "|" \o ToString(effects')
                  \o "|" \o ToString(queue') \o "|" \o (IF pending' THEN "1" ELSE "0")
                  \o "|" \o RecordCode(journal'))
LostService ==
    /\ phase - LostFrom \in DOMAIN Lost
    /\ LET at == phase - LostFrom
           op == Lost[at] IN
        /\ phase' = phase + 1
        /\ UNCHANGED <<authority, receipt, effects>>
        /\ queue' = IF op = "Recover" THEN 1 ELSE 0
        /\ pending' = CASE op \in {"Reopen", "Cancel"} -> FALSE [] op = "Restore" -> TRUE [] OTHER -> pending
        /\ journal' = CASE op = "Decided" -> Append(journal, "PolicyDecision")
                       [] op = "Cancel" -> journal \o <<"ActionAbandoned", "RunCancelled">>
                       [] OTHER -> journal
        /\ state' = IF op = "Cancel" THEN "Finished" ELSE state
        /\ outcome' = IF op = "Missing" THEN "ReceiptMissing" ELSE outcome
        /\ commands' = IF op = "Cancel" THEN MaxCommands ELSE commands
        /\ PrintT("VBROW:Lost|" \o (IF at < 10 THEN "0" ELSE "") \o ToString(at) \o "|" \o op \o "|" \o ToString(effects')
                  \o "|" \o ToString(queue') \o "|" \o (IF pending' THEN "1" ELSE "0")
                  \o "|" \o RecordCode(journal'))
Service == ColdService \/ LostService \/
    (phase = 0 /\ UNCHANGED <<phase, effects, queue>> /\
        (RegisteredCompletion \/ ReconcileMissingReceipt \/ LegacyCompletion \/ DuplicateCompletion))
Stop == commands = MaxCommands
Next == Service \/ (Stop /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)

TypeOK ==
    /\ authority \in Authorities
    /\ receipt \in Receipts
    /\ pending \in BOOLEAN
    /\ journal \in Seq(RecordKinds)
    /\ state \in States
    /\ outcome \in Outcomes
    /\ commands \in 0..MaxCommands
    /\ phase \in 0..(LostFrom + Len(Lost) + 1) /\ effects \in 0..1 /\ queue \in 0..1
HistoryBounded == Len(journal) <= IF phase = 0 THEN 4 ELSE 5
ColdCustody == phase \in 2..LostFrom =>
    /\ receipt = "Valid" /\ effects = 1
    /\ (pending <=> Cuts[phase-1] \in {"Execute", "Restore", "Reconcile"})
    /\ (queue = 1 <=> Cuts[phase-1] \in {"Execute", "Recover", "Reconcile"})
    /\ (state = "Finished" <=> phase > Len(Cuts))
    /\ journal = IF phase > Len(Cuts) THEN <<"PolicyDecision">> \o CompletionRecords ELSE <<"PolicyDecision">>
Holds(kind) == \E i \in DOMAIN journal : journal[i] = kind
\* An outcome in the journal is one that the target really has, and the effect was decided first.
OutcomeHasItsEffect == phase # 0 =>
    /\ (Holds("ActionCompletedEnvelope") => effects = 1)
    /\ (effects > 0 => Holds("PolicyDecision"))
\* Once a decision is in the journal a restart never does the action (again).
DoneAtMostOnce == [][effects' > effects => ~Holds("PolicyDecision")]_vars
CompletionState == phase = 0 =>
    /\ (state = "Finished" => /\ ~pending /\ journal = CompletionRecords
        /\ authority = "Current" /\ receipt = "Valid")
    /\ (state = "Pending" => /\ pending /\ journal = <<>>)
NoDuplicateEnvelope == Cardinality({i \in DOMAIN journal : journal[i] = "ActionCompletedEnvelope"}) <= 1
RefusalPreservesDurability ==
    [][phase = 0 /\ ((RegisteredCompletion /\ ~(authority = "Current" /\ receipt = "Valid"))
         \/ ReconcileMissingReceipt \/ LegacyCompletion)
       => /\ journal' = journal /\ pending' = pending /\ state' = state]_vars
EventuallySettled == <> (commands = MaxCommands)
StateConstraint == commands <= MaxCommands
====
