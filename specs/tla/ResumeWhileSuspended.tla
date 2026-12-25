---- MODULE ResumeWhileSuspended ----
EXTENDS Naturals, Sequences, TLC

\* One run that is suspended on a wait, an ask, an action or an open gate. Resume keeps a
\* live suspension (its authority and its step) and journals nothing new. Only
\* an unarmed run is driven. An answer acknowledged against the live ask
\* boundary must still apply, and a due wait must leave the timer queue.

Scenarios == {"wait-live", "wait-due-no-successor", "ask-validated",
              "ask-unvalidated", "action-live", "unarmed", "gate-open"}
Boundaries == {"None", "Wait", "Ask", "Action"}
Outcomes == {"None", "AlreadySuspended", "Resumed", "GateOpen"}
Phases == {"resume", "commit", "timer", "done"}

VARIABLES scenario, bk, armed, gate, due, ack, auth, started, applied,
          consumed, outcome, writes, phase
vars == <<scenario, bk, armed, gate, due, ack, auth, started, applied,
          consumed, outcome, writes, phase>>

Init ==
    /\ scenario \in Scenarios
    /\ bk = CASE scenario \in {"unarmed", "gate-open"} -> "None"
              [] scenario \in {"ask-validated", "ask-unvalidated"} -> "Ask"
              [] scenario = "action-live" -> "Action"
              [] OTHER -> "Wait"
    /\ armed = (bk /= "None")
    /\ gate = (scenario = "gate-open")
    /\ due = (scenario = "wait-due-no-successor")
    /\ auth = 1
    /\ ack = IF scenario = "ask-validated" THEN auth ELSE 0
    /\ started = 0
    /\ applied = FALSE
    /\ consumed = FALSE
    /\ outcome = "None"
    /\ writes = 0
    /\ phase = "resume"

\* Resume never replaces a live boundary: no new step start, no new authority.
Resume ==
    /\ phase = "resume"
    /\ IF gate
       THEN /\ outcome' = "GateOpen"
            /\ UNCHANGED <<bk, started, writes>>
       ELSE IF bk = "Action"
            \* The drive finds the same ticket: the resume is recorded, nothing restarts.
            THEN /\ outcome' = "Resumed"
                 /\ writes' = writes + 1
                 /\ UNCHANGED <<bk, started>>
       ELSE IF bk /= "None"
            THEN /\ outcome' = "AlreadySuspended"
                 /\ UNCHANGED <<bk, started, writes>>
            ELSE /\ outcome' = "Resumed"
                 /\ bk' = "Wait"
                 /\ started' = started + 1
                 /\ writes' = writes + 3
    /\ phase' = "commit"
    /\ UNCHANGED <<scenario, armed, gate, due, ack, auth, applied, consumed>>

\* An acknowledged answer applies while its ask authority is still the live one.
Commit ==
    /\ phase = "commit"
    /\ IF ack /= 0
       THEN IF bk = "Ask" /\ ack = auth
            THEN /\ applied' = TRUE
                 /\ bk' = "None"
                 /\ UNCHANGED ack
            ELSE /\ ack' = 0
                 /\ UNCHANGED <<applied, bk>>
       ELSE UNCHANGED <<ack, applied, bk>>
    /\ phase' = "timer"
    /\ UNCHANGED <<scenario, armed, gate, due, auth, started, consumed, outcome, writes>>

\* A due wait leaves the timer queue whether or not its step has a successor.
Fire ==
    LET nextConsumed == IF due THEN TRUE ELSE consumed
        nextBk == IF due THEN "None" ELSE bk
    IN /\ phase = "timer"
       /\ consumed' = nextConsumed
       /\ due' = IF due THEN FALSE ELSE due
       /\ bk' = nextBk
       /\ phase' = "done"
       /\ PrintT("VBROW:" \o scenario \o "|" \o outcome \o "|" \o nextBk
                 \o "|" \o ToString(started) \o "|" \o ToString(writes)
                 \o "|" \o (IF ack /= 0 THEN "acked" ELSE "none")
                 \o "|" \o (IF applied THEN "1" ELSE "0")
                 \o "|" \o (IF nextConsumed THEN "1" ELSE "0"))
       /\ UNCHANGED <<scenario, armed, gate, ack, auth, started, applied, outcome, writes>>

Next == Resume \/ Commit \/ Fire \/ (phase = "done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Resume) /\ WF_vars(Commit) /\ WF_vars(Fire)

TypeOK ==
    /\ scenario \in Scenarios
    /\ bk \in Boundaries
    /\ armed \in BOOLEAN /\ gate \in BOOLEAN /\ due \in BOOLEAN
    /\ ack \in 0..2 /\ auth \in 1..2
    /\ started \in 0..2 /\ writes \in 0..6
    /\ applied \in BOOLEAN /\ consumed \in BOOLEAN
    /\ outcome \in Outcomes /\ phase \in Phases

\* A live suspended step is never started again by a resume.
AtMostOneLiveStep == armed => started = 0

\* An acknowledged answer never loses its authority before it applies.
AcknowledgedAnswerAuthoritative == ack /= 0 => (ack = auth \/ applied)

\* A resume that reports a live suspension journals nothing.
LiveResumeJournalsNothing == outcome = "AlreadySuspended" => writes = 0

DueWaitConsumed == [](due => <>(~due))
AcknowledgedAnswerApplies == [](ack /= 0 => <>applied)
Progress == <>(phase = "done")
====
