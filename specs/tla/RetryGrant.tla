---- MODULE RetryGrant ----
EXTENDS Integers, Sequences, TLC

CONSTANT MaxMask
Masks == 0..MaxMask

VARIABLES phase, mask, scheduled, failed, authorized, completed, outcome
vars == <<phase, mask, scheduled, failed, authorized, completed, outcome>>

MaskDomain == {-1} \cup Masks
Phases == {"SeedSchedule", "MarkFailure", "PreAuthorization", "Grant",
           "DuplicateGrant", "BadSchedule", "Match", "ScheduleDuplicate",
           "StaleCompletion", "WrongAbi", "Completion", "CompletionDuplicate",
           "OldSchedule", "Done"}
Outcomes == {"Seeded", "Apply", "FailureRecorded",
             "NonIdempotentActionBlocked", "Granted", "ReplayDivergence",
             "Duplicate"}

Init == /\ phase = "SeedSchedule"
        /\ mask = -1
        /\ scheduled = 0
        /\ failed = FALSE
        /\ authorized = 0
        /\ completed = FALSE
        /\ outcome = "Seeded"

MaskCode(value) == IF value = -1 THEN "-" ELSE ToString(value)
ScheduleCode(value) == CASE value = 0 -> "none"
                          [] value = 1 -> "old"
                          [] value = 2 -> "retry"
BoolCode(value, yes, no) == IF value THEN yes ELSE no
Emit(maskValue, operation, result, schedule, hasFailed, hasGrant, isCompleted, fence) ==
    PrintT("VBROW:" \o MaskCode(maskValue) \o "|" \o ToString(
        CASE phase = "SeedSchedule" -> 0 [] phase = "MarkFailure" -> 1
          [] phase = "PreAuthorization" -> 2 [] phase = "Grant" -> 3
          [] phase = "DuplicateGrant" -> 4 [] phase = "BadSchedule" -> 0
          [] phase = "Match" -> 1 [] phase = "ScheduleDuplicate" -> 2
          [] phase = "StaleCompletion" -> 3 [] phase = "WrongAbi" -> 4
          [] phase = "Completion" -> 5 [] phase = "CompletionDuplicate" -> 6
          [] phase = "OldSchedule" -> 7)
        \o "|" \o operation \o "|" \o result
        \o "|" \o ScheduleCode(schedule)
        \o "|" \o BoolCode(hasFailed, "failed", "open")
        \o "|" \o BoolCode(hasGrant, "2", "none")
        \o "|" \o BoolCode(isCompleted, "complete", "open")
        \o "|" \o fence)

SeedSchedule ==
    /\ phase = "SeedSchedule"
    /\ phase' = "MarkFailure"
    /\ scheduled' = 1
    /\ outcome' = "Apply"
    /\ UNCHANGED <<mask, failed, authorized, completed>>
    /\ Emit(-1, "seed-schedule", "Apply", 1, FALSE, FALSE, FALSE, "1")

MarkFailure ==
    /\ phase = "MarkFailure"
    /\ phase' = "PreAuthorization"
    /\ failed' = TRUE
    /\ outcome' = "FailureRecorded"
    /\ UNCHANGED <<mask, scheduled, authorized, completed>>
    /\ Emit(-1, "mark-failed", "FailureRecorded", 1, TRUE, FALSE, FALSE, "-")

PreAuthorizationRefusal ==
    /\ phase = "PreAuthorization"
    /\ phase' = "Grant"
    /\ outcome' = "NonIdempotentActionBlocked"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(-1, "preauth-schedule", "NonIdempotentActionBlocked",
            scheduled, failed, FALSE, completed, "2")

AuthorizeRetry ==
    /\ phase = "Grant"
    /\ phase' = "DuplicateGrant"
    /\ authorized' = 2
    /\ outcome' = "Granted"
    /\ UNCHANGED <<mask, scheduled, failed, completed>>
    /\ Emit(-1, "grant", "Granted", scheduled, failed, TRUE, completed, "-")

DuplicateGrant ==
    /\ phase = "DuplicateGrant"
    /\ mask' \in Masks
    /\ phase' = IF mask' = 0 THEN "Match" ELSE "BadSchedule"
    /\ outcome' = "ReplayDivergence"
    /\ UNCHANGED <<scheduled, failed, authorized, completed>>
    /\ Emit(-1, "duplicate-grant", "ReplayDivergence",
            scheduled, failed, TRUE, completed, "-")

BadSchedule ==
    /\ phase = "BadSchedule"
    /\ mask \in Masks \ {0}
    /\ phase' = "Match"
    /\ outcome' = "ReplayDivergence"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(mask, "bad-schedule", "ReplayDivergence",
            scheduled, failed, TRUE, completed, "2")

MatchingRetry ==
    /\ phase = "Match"
    /\ phase' = "ScheduleDuplicate"
    /\ scheduled' = 2
    /\ failed' = FALSE
    /\ authorized' = 0
    /\ outcome' = "Apply"
    /\ UNCHANGED <<mask, completed>>
    /\ Emit(mask, "matching-retry", "Apply", 2, FALSE, FALSE, completed, "2")

DuplicateSchedule ==
    /\ phase = "ScheduleDuplicate"
    /\ phase' = "StaleCompletion"
    /\ outcome' = "Duplicate"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(mask, "duplicate-schedule", "Duplicate",
            scheduled, failed, FALSE, completed, "2")

StaleCompletion ==
    /\ phase = "StaleCompletion"
    /\ phase' = "WrongAbi"
    /\ outcome' = "ReplayDivergence"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(mask, "stale-completion", "ReplayDivergence",
            scheduled, failed, FALSE, completed, "1")

WrongAbi ==
    /\ phase = "WrongAbi"
    /\ phase' = "Completion"
    /\ outcome' = "ReplayDivergence"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(mask, "wrong-abi", "ReplayDivergence", scheduled, failed, FALSE, completed, "2")

CompleteRetry ==
    /\ phase = "Completion"
    /\ phase' = "CompletionDuplicate"
    /\ completed' = TRUE
    /\ outcome' = "Apply"
    /\ UNCHANGED <<mask, scheduled, failed, authorized>>
    /\ Emit(mask, "completion", "Apply", scheduled, failed, FALSE, TRUE, "2")

DuplicateCompletion ==
    /\ phase = "CompletionDuplicate"
    /\ phase' = "OldSchedule"
    /\ outcome' = "Duplicate"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(mask, "duplicate-completion", "Duplicate",
            scheduled, failed, FALSE, completed, "2")

OldScheduleBlocked ==
    /\ phase = "OldSchedule"
    /\ phase' = "Done"
    /\ outcome' = "NonIdempotentActionBlocked"
    /\ UNCHANGED <<mask, scheduled, failed, authorized, completed>>
    /\ Emit(mask, "old-schedule", "NonIdempotentActionBlocked",
            scheduled, failed, FALSE, completed, "1")

Terminal == /\ phase = "Done" /\ UNCHANGED vars
Next == SeedSchedule \/ MarkFailure \/ PreAuthorizationRefusal \/ AuthorizeRetry
        \/ DuplicateGrant \/ BadSchedule \/ MatchingRetry \/ DuplicateSchedule
        \/ StaleCompletion \/ WrongAbi \/ CompleteRetry \/ DuplicateCompletion
        \/ OldScheduleBlocked \/ Terminal

TypeOK == /\ phase \in Phases
          /\ mask \in MaskDomain
          /\ scheduled \in {0, 1, 2}
          /\ failed \in BOOLEAN
          /\ authorized \in {0, 2}
          /\ completed \in BOOLEAN
          /\ outcome \in Outcomes

TrackerSafety ==
    /\ (phase \in {"MarkFailure", "PreAuthorization", "Grant",
                    "DuplicateGrant", "BadSchedule", "Match"}
       => /\ scheduled = 1 /\ ~completed)
    /\ (phase \in {"SeedSchedule", "MarkFailure", "PreAuthorization"}
       => authorized = 0)
    /\ (phase = "Grant" => authorized = 0)
    /\ (phase \in {"DuplicateGrant", "BadSchedule", "Match"} => authorized = 2)
    /\ (phase = "SeedSchedule" => /\ scheduled = 0 /\ ~failed)
    /\ (phase = "MarkFailure" => /\ scheduled = 1 /\ ~failed)
    /\ (phase \in {"PreAuthorization", "Grant", "DuplicateGrant", "BadSchedule", "Match"}
       => failed)
    /\ (phase \in {"ScheduleDuplicate", "StaleCompletion", "WrongAbi", "Completion",
                    "CompletionDuplicate", "OldSchedule", "Done"}
       => /\ scheduled = 2 /\ ~failed /\ authorized = 0)
    /\ (phase \in {"CompletionDuplicate", "OldSchedule", "Done"} => completed)
    /\ (phase \in {"SeedSchedule", "MarkFailure", "PreAuthorization", "Grant",
                    "DuplicateGrant", "BadSchedule", "Match", "ScheduleDuplicate",
                    "StaleCompletion", "WrongAbi", "Completion"} => ~completed)
    /\ (phase = "Done" => mask \in Masks)

OutcomeCoherent ==
    /\ (phase = "SeedSchedule" => outcome = "Seeded")
    /\ (phase = "MarkFailure" => outcome = "Apply")
    /\ (phase = "PreAuthorization" => outcome = "FailureRecorded")
    /\ (phase = "Grant" => outcome = "NonIdempotentActionBlocked")
    /\ (phase = "DuplicateGrant" => outcome = "Granted")
    /\ (phase \in {"BadSchedule", "Match"} => outcome = "ReplayDivergence")
    /\ (phase = "ScheduleDuplicate" => outcome = "Apply")
    /\ (phase = "StaleCompletion" => outcome = "Duplicate")
    /\ (phase \in {"WrongAbi", "Completion"} => outcome = "ReplayDivergence")
    /\ (phase = "CompletionDuplicate" => outcome = "Apply")
    /\ (phase = "OldSchedule" => outcome = "Duplicate")
    /\ (phase = "Done" => outcome = "NonIdempotentActionBlocked")

FiniteProgress == <> (phase = "Done")
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
====
