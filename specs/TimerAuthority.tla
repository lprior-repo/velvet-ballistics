---- MODULE TimerAuthority ----
EXTENDS Naturals, Sequences

\* repeated_timer_dst.rs. One run, two consecutive zero-delay WaitUntil
\* steps, identical kind and deadline, already due at the same instant.
\* The generations 1 and 2 are ranks of captured authorities, not journal
\* sequence numbers. Zero means finished. A delivery carries no step ID.
\* Only timer commands compete, with at most two queued at once. Successful
\* journal writes and drive to the next wait or finish are atomic here.
\* No early fires, restarts, clock drift, allocation failures or fairness.

VARIABLES history, generation, inbox, op, presented, accepted
vars == <<history, generation, inbox, op, presented, accepted>>

Init ==
    /\ history = <<>>
    /\ generation = 1
    /\ inbox = <<>>
    /\ op = "Init"
    /\ presented = 0
    /\ accepted = FALSE

\* A captured entry may be presented any number of times, even after
\* completion. Queue capacity is a bound on schedules, not a refusal.
Captured == IF history = <<>> THEN {1} ELSE {1, 2}

Enqueue(token) ==
    /\ Len(inbox) < 2
    /\ op' = "Enqueue"
    /\ presented' = token
    /\ accepted' = (token = generation)
    /\ inbox' = IF accepted' THEN Append(inbox, token) ELSE inbox
    /\ UNCHANGED <<history, generation>>

Resolve ==
    /\ history' = Append(history, Len(history) + 1)
    /\ generation' = IF generation = 1 THEN 2 ELSE 0

\* A second queued copy can be stale by dispatch. Pop even on refusal.
Dispatch ==
    /\ inbox # <<>>
    /\ op' = "Dispatch"
    /\ presented' = Head(inbox)
    /\ inbox' = Tail(inbox)
    /\ accepted' = (Head(inbox) = generation)
    /\ IF accepted' THEN Resolve ELSE UNCHANGED <<history, generation>>

\* An idle tick resolves a due timer only when no command is queued.
AutoExpire ==
    /\ Len(inbox) = 0
    /\ generation # 0
    /\ op' = "Auto"
    /\ presented' = generation
    /\ accepted' = TRUE
    /\ Resolve
    /\ UNCHANGED inbox

Next == (\E token \in Captured : Enqueue(token)) \/ Dispatch \/ AutoExpire
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ history \in {<<>>, <<1>>, <<1, 2>>}
    /\ generation \in 0..2
    /\ inbox \in Seq({1, 2})
    /\ Len(inbox) <= 2
    /\ op \in {"Init", "Enqueue", "Dispatch", "Auto"}
    /\ presented \in 0..2
    /\ accepted \in BOOLEAN

GenerationAdvances ==
    generation = (CASE Len(history) = 0 -> 1 [] Len(history) = 1 -> 2 [] OTHER -> 0)

EnqueueAuthority ==
    [][op' = "Enqueue" =>
        /\ (accepted' <=> presented' = generation)
        /\ inbox' = (IF presented' = generation THEN Append(inbox, presented') ELSE inbox)
        /\ UNCHANGED <<history, generation>>]_vars

DispatchAuthority ==
    [][op' = "Dispatch" =>
        /\ inbox # <<>>
        /\ presented' = Head(inbox)
        /\ inbox' = Tail(inbox)
        /\ (accepted' <=> presented' = generation)]_vars

ResolutionHistory ==
    [][IF accepted' /\ op' \in {"Dispatch", "Auto"}
       THEN history' = Append(history, presented')
       ELSE UNCHANGED <<history, generation>>]_vars

AutoPriority ==
    [][op' = "Auto" =>
        /\ inbox = <<>>
        /\ generation # 0
        /\ accepted'
        /\ presented' = generation
        /\ UNCHANGED inbox]_vars
====
