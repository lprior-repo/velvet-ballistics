---- MODULE RecoveryReplay ----
EXTENDS Naturals, Sequences, FiniteSets

\* Full-journal action projection of vb_storage::recovery::replay::replay_events.
\* One run, one positive attempt, no retry authority. Each (action, step)
\* has one valid ticket, slot pair and ABI. A and B denote different valid
\* completion envelopes for that same ticket. No legacy completion records.
\* The tracker applies evidence. Recovery does not call an external action.
CONSTANT RunId, StepId, ActionId, Attempt, MaxEvents
ASSUME /\ Cardinality(RunId) = 1 /\ Attempt = {1}
       /\ StepId # {} /\ ActionId # {} /\ MaxEvents \in Nat \ {0}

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

\* Include malformed order, duplicates and conflicting completions as input.
\* A crash freezes the journal at any nonempty prefix, including the bound.
Write ==
    /\ status = "Writing" /\ Len(journal) < MaxEvents
    /\ \E e \in ActionEvent : journal' = Append(journal, e)
    /\ UNCHANGED <<status, replay_index, scheduled, resolved, effects>>

BeginRecovery ==
    /\ status = "Writing" /\ Len(journal) > 0
    /\ status' = "Replaying"
    /\ UNCHANGED <<journal, replay_index, scheduled, resolved, effects>>

\* ActionReplayTracker in crates/vb_storage/src/recovery/types/replay.rs.
\* A repeated schedule is a duplicate only while unresolved. A matching
\* completion remains a duplicate after resolution. replay/core.rs checks
\* schedule authority for envelopes, but accepts a first failure by itself.
Classify(e) ==
    LET k == e.key
        prior == resolved[k]
    IN IF e.kind \in Completions
       THEN IF k \notin scheduled THEN "ReplayDivergence"
            ELSE CASE prior = "Open" -> "Apply"
                   [] prior = e.kind -> "Duplicate"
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

\* Check actual applications, not uniqueness of rows in the input. This
\* includes every key regardless of policy. The log is a sequence so that
\* a second application cannot disappear through set insertion.
NoDuplicateNonIdempotent ==
    \A k \in Keys :
        LET ids == {i \in DOMAIN effects : effects[i].key = k}
        IN /\ Cardinality({i \in ids : effects[i].kind = "Scheduled"}) <= 1
           /\ Cardinality({i \in ids : effects[i].kind \in Resolutions}) <= 1

\* Independent prefix specification using only raw journal positions.
Kinds(k, n) ==
    {journal[i].kind : i \in {j \in 1..n : journal[j].key = k}}

Violation(i) ==
    LET e == journal[i]
        before == Kinds(e.key, i - 1)
        ends == before \cap Resolutions
    IN IF e.kind \in Completions /\
          ("Scheduled" \notin before \/ ((ends \cap Completions) \ {e.kind}) # {})
       THEN "ReplayDivergence"
       ELSE IF ends # {} /\ (e.kind \notin Completions \/ "Failed" \in ends)
            THEN "NonIdempotentActionBlocked"
            ELSE "OK"

FirstApplications(n) ==
    LET first == SelectSeq([i \in 1..n |-> i],
                       LAMBDA i : \A j \in 1..(i - 1) : journal[i] # journal[j])
    IN [i \in DOMAIN first |-> journal[first[i]]]

ReplaySafe ==
    /\ \A i \in 1..replay_index : Violation(i) = "OK"
    /\ effects = FirstApplications(replay_index)
    /\ \A k \in Keys :
        LET seen == Kinds(k, replay_index)
            ends == seen \cap Resolutions
        IN /\ (k \in scheduled) = ("Scheduled" \in seen)
           /\ IF ends = {} THEN resolved[k] = "Open" ELSE ends = {resolved[k]}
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
====
