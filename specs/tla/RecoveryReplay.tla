---- MODULE RecoveryReplay ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* Full-journal projection of replay_events and ActionReplayTracker.
\* One run, action, attempt, and two steps; B has an invalid value digest.
CONSTANT RunId, StepId, ActionId, Attempt, MaxEvents
ASSUME /\ Cardinality(RunId) = 1 /\ Attempt = {1}
       /\ Cardinality(StepId) = 2 /\ Cardinality(ActionId) = 1
       /\ MaxEvents = 4

Keys == RunId \X StepId \X ActionId \X Attempt
Completions == {"CompleteA", "CompleteB"}
Resolutions == Completions \cup {"Failed"}
ActionEvent == [key : Keys, kind : Resolutions \cup {"Scheduled"}]
Errors == {"NonIdempotentActionBlocked", "ReplayDivergence"}
Terminal == Errors \cup {"Complete"}

VARIABLES journal, replay_index, scheduled, resolved, effects, status
vars == <<journal, replay_index, scheduled, resolved, effects, status>>

Init ==
    /\ journal = <<>>
    /\ replay_index = 0
    /\ scheduled = {}
    /\ resolved = [k \in Keys |-> "Open"]
    /\ effects = <<>>
    /\ status = "Writing"

Write ==
    /\ status = "Writing" /\ Len(journal) < MaxEvents
    /\ \E e \in ActionEvent : journal' = Append(journal, e)
    /\ UNCHANGED <<status, replay_index, scheduled, resolved, effects>>

BeginRecovery ==
    /\ status = "Writing" /\ Len(journal) > 0
    /\ status' = "Replaying"
    /\ UNCHANGED <<journal, replay_index, scheduled, resolved, effects>>

Classify(e) ==
    LET k == e.key
        prior == resolved[k]
    IN IF e.kind = "CompleteB" THEN "ReplayDivergence"
       ELSE IF e.kind = "CompleteA"
       THEN IF k \notin scheduled THEN "ReplayDivergence"
            ELSE CASE prior = "Open" -> "Apply"
                   [] prior = "CompleteA" -> "Duplicate"
                   [] prior = "Failed" -> "NonIdempotentActionBlocked"
                   [] OTHER -> "ReplayDivergence"
       ELSE IF prior # "Open" THEN "NonIdempotentActionBlocked"
            ELSE IF e.kind = "Scheduled" /\ k \in scheduled
                 THEN "Duplicate" ELSE "Apply"

ReplayNext ==
    /\ status = "Replaying" /\ replay_index < Len(journal)
    /\ UNCHANGED journal
    /\ LET e == journal[replay_index + 1]
           decision == Classify(e)
       IN IF decision \in Errors
          THEN /\ status' = decision
               /\ UNCHANGED <<replay_index, scheduled, resolved, effects>>
          ELSE /\ replay_index' = replay_index + 1
               /\ UNCHANGED status
               /\ IF decision = "Duplicate"
                  THEN UNCHANGED <<scheduled, resolved, effects>>
                  ELSE /\ effects' = Append(effects, e)
                       /\ IF e.kind = "Scheduled"
                          THEN /\ scheduled' = scheduled \cup {e.key}
                               /\ UNCHANGED resolved
                          ELSE /\ resolved' = [resolved EXCEPT ![e.key] = e.kind]
                               /\ UNCHANGED scheduled

ReplayComplete ==
    /\ status = "Replaying" /\ replay_index = Len(journal)
    /\ status' = "Complete"
    /\ UNCHANGED <<journal, replay_index, scheduled, resolved, effects>>

Next == Write \/ BeginRecovery \/ ReplayNext \/ ReplayComplete
        \/ (status \in Terminal /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

TypeOK ==
    /\ Len(journal) <= MaxEvents
    /\ \A i \in DOMAIN journal : journal[i] \in ActionEvent
    /\ replay_index \in 0..Len(journal)
    /\ scheduled \subseteq Keys
    /\ resolved \in [Keys -> Resolutions \cup {"Open"}]
    /\ status \in Terminal \cup {"Writing", "Replaying"}
    /\ status = "Writing" => replay_index = 0
    /\ status # "Writing" => Len(journal) > 0

NoDuplicateNonIdempotent ==
    \A k \in Keys :
        LET ids == {i \in DOMAIN effects : effects[i].key = k}
        IN /\ Cardinality({i \in ids : effects[i].kind = "Scheduled"}) <= 1
           /\ Cardinality({i \in ids : effects[i].kind \in Resolutions}) <= 1

Kinds(k, n) ==
    {journal[i].kind : i \in {j \in 1..n : journal[j].key = k}}

Violation(i) ==
    LET e == journal[i]
        before == Kinds(e.key, i - 1)
        ends == before \cap Resolutions
    IN IF e.kind = "CompleteB" \/ (e.kind = "CompleteA" /\
          ("Scheduled" \notin before \/ ((ends \cap Completions) \ {e.kind}) # {}))
       THEN "ReplayDivergence"
       ELSE IF ends # {} /\ (e.kind \notin Completions \/ "Failed" \in ends)
            THEN "NonIdempotentActionBlocked"
            ELSE "OK"

FirstApplications(n) ==
    LET first == SelectSeq([i \in 1..n |-> i],
                       LAMBDA i :
                           IF journal[i].kind = "Scheduled"
                           THEN \A j \in 1..(i - 1) :
                                    journal[j].key # journal[i].key
                                    \/ journal[j].kind # "Scheduled"
                           ELSE IF journal[i].kind = "CompleteA"
                           THEN \A j \in 1..(i - 1) :
                                    journal[j].key # journal[i].key
                                    \/ journal[j].kind # "CompleteA"
                           ELSE TRUE)
    IN first

ReplaySafe ==
    /\ \A i \in 1..replay_index : Violation(i) = "OK"
    /\ Len(effects) = Len(FirstApplications(replay_index))
    /\ \A i \in DOMAIN effects : effects[i] = journal[FirstApplications(replay_index)[i]]
    /\ \A k \in Keys :
        LET seen == Kinds(k, replay_index)
            ends == seen \cap Resolutions
        IN /\ (k \in scheduled) = ("Scheduled" \in seen)
           /\ IF ends = {} THEN resolved[k] = "Open"
              ELSE IF "CompleteA" \in ends THEN resolved[k] = "CompleteA"
                   ELSE IF "CompleteB" \in ends THEN resolved[k] = "CompleteB"
                        ELSE resolved[k] = "Failed"
    /\ status \in Errors =>
        /\ replay_index < Len(journal)
        /\ Violation(replay_index + 1) = status
    /\ status = "Complete" => replay_index = Len(journal)

RecoveryReadOnly == [][status # "Writing" => UNCHANGED journal]_vars
ReplayOrder ==
    [][IF status = "Replaying" /\ replay_index < Len(journal)
       THEN IF Violation(replay_index + 1) = "OK"
            THEN replay_index' = replay_index + 1
            ELSE /\ status' = Violation(replay_index + 1)
                 /\ UNCHANGED <<replay_index, scheduled, resolved, effects>>
       ELSE replay_index' = replay_index]_vars

RecoveryProgress == <>(status \in Terminal /\ Len(journal) > 0)

KindCode(kind) == CASE kind = "Scheduled" -> "S"
                       [] kind = "CompleteA" -> "A"
                       [] kind = "CompleteB" -> "B"
                       [] kind = "Failed" -> "F"
EventCode(e) == (IF e.key[2] = 1 THEN "0" ELSE "1") \o KindCode(e.kind)
RECURSIVE JournalCode(_, _)
JournalCode(events, i) == IF i > Len(events) THEN ""
                         ELSE EventCode(events[i]) \o JournalCode(events, i + 1)
DecisionCode(i, outcome) ==
    IF i <= replay_index THEN
        IF Violation(i) = "ReplayDivergence" THEN "V"
        ELSE IF Violation(i) = "NonIdempotentActionBlocked" THEN "N"
        ELSE IF journal[i].kind = "Scheduled"
           THEN IF \E j \in 1..(i - 1) : journal[j].key = journal[i].key
                    /\ journal[j].kind = "Scheduled" THEN "D" ELSE "A"
        ELSE IF journal[i].kind = "CompleteA"
           THEN IF Violation(i) = "OK" /\ \E j \in 1..(i - 1) : journal[j].key = journal[i].key
                    /\ journal[j].kind = "CompleteA" THEN "D" ELSE "A"
        ELSE IF journal[i].kind = "Failed" THEN "A" ELSE "-"
    ELSE IF outcome \in Errors /\ i = replay_index + 1
         THEN IF outcome = "NonIdempotentActionBlocked" THEN "N" ELSE "V"
         ELSE "-"
RECURSIVE Decisions(_, _, _)
Decisions(events, i, outcome) == IF i > Len(events) THEN ""
                                  ELSE DecisionCode(i, outcome) \o Decisions(events, i + 1, outcome)
KeyState(k) == (IF k \in scheduled THEN "1" ELSE "0")
              \o CASE resolved[k] = "Open" -> "O"
                    [] resolved[k] = "CompleteA" -> "C"
                    [] resolved[k] = "CompleteB" -> "C"
                    [] resolved[k] = "Failed" -> "F"
KeyStates == KeyState(CHOOSE k \in Keys : k[2] = 1)
              \o KeyState(CHOOSE k \in Keys : k[2] = 2)
Row(outcome) == PrintT("VBROW:" \o JournalCode(journal, 1) \o "|"
                       \o Decisions(journal, 1, outcome) \o "|" \o KeyStates
                       \o "|" \o outcome)
Export ==
    IF status = "Writing" /\ Len(journal) = 0
       THEN PrintT("VBROW:||0O0O|Complete")
       ELSE IF status = "Complete" THEN PrintT("VBROW:" \o JournalCode(journal, 1) \o "|"
                     \o Decisions(journal, 1, "Complete") \o "|" \o KeyStates \o "|Complete")
            ELSE IF status \in Errors THEN PrintT("VBROW:" \o JournalCode(journal, 1) \o "|"
                     \o Decisions(journal, 1, status) \o "|" \o KeyStates \o "|" \o status)
                 ELSE TRUE
====
