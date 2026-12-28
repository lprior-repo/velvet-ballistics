---- MODULE AskLifecycle ----
EXTENDS Naturals, Sequences, TLC

\* One run that stands at an Ask with a timeout, on a strict journal. A client
\* answers, the deadline passes, the shard ticks, the server crashes and recovers.
\* An answer is acknowledged when it is queued; the tick writes it. Of a queued
\* answer and a due timer either may be served first, and after a restart the
\* deadline either stands or is counted again, so a path can have several outcomes.
\* What may happen next depends only on the path, so each outcome can go on.
Answers == 2
Ticks == 2

VARIABLES run, queued, due, acked, rows, sent, ticks, expired, crashed, path, reply
state == <<run, queued, due, acked, rows>>
counters == <<sent, ticks, expired, crashed>>
vars == <<state, counters, path, reply>>

Init == /\ run = "Asking" /\ queued = 0 /\ due = FALSE /\ acked = 0
        /\ rows = [answered |-> 0, timedOut |-> 0, finished |-> 0, failed |-> 0]
        /\ sent = 0 /\ ticks = 0 /\ expired = FALSE /\ crashed = FALSE
        /\ path = "" /\ reply = "-"

Open(where) == IF where = "Asking" THEN "open" ELSE "closed"
Step(op) ==
    /\ path' = (IF path = "" THEN op ELSE path \o "," \o op)
    /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o Open(run') \o "|"
              \o ToString(rows'.answered) \o ToString(rows'.timedOut)
              \o ToString(rows'.finished) \o ToString(rows'.failed))

Answer == /\ sent < Answers /\ sent' = sent + 1
          /\ IF run = "Asking"
             THEN reply' = "Accepted" /\ queued' = queued + 1 /\ acked' = acked + 1
             ELSE reply' = "Refused" /\ UNCHANGED <<queued, acked>>
          /\ UNCHANGED <<run, due, rows, ticks, expired, crashed>> /\ Step("answer")
Expire == /\ ~expired /\ expired' = TRUE /\ due' = (run = "Asking") /\ reply' = "-"
          /\ UNCHANGED <<run, queued, acked, rows, sent, ticks, crashed>> /\ Step("expire")

ServeAnswer == /\ queued > 0 /\ queued' = queued - 1
               /\ IF run = "Asking"
                  THEN /\ run' = "Finished" /\ due' = FALSE
                       /\ rows' = [rows EXCEPT !.answered = @ + 1, !.finished = @ + 1]
                  ELSE UNCHANGED <<run, rows, due>>
ServeTimer == /\ due /\ run = "Asking" /\ run' = "Failed" /\ due' = FALSE
              /\ rows' = [rows EXCEPT !.timedOut = @ + 1, !.failed = @ + 1]
              /\ UNCHANGED queued
ServeNothing == queued = 0 /\ ~due /\ UNCHANGED <<run, queued, due, rows>>
Tick == /\ ticks < Ticks /\ ticks' = ticks + 1
        /\ ServeAnswer \/ ServeTimer \/ ServeNothing
        /\ reply' = "Ok" /\ UNCHANGED <<acked, sent, expired, crashed>> /\ Step("tick")

\* The queue and the acknowledgements in it are lost. The ask, its ticket and its
\* rows come back from the journal.
Crash == /\ ~crashed /\ crashed' = TRUE
         /\ queued' = 0 /\ due' \in {due, FALSE}
         /\ reply' = (IF run = "Asking" THEN "Recovered" ELSE "Over")
         /\ UNCHANGED <<run, acked, rows, sent, ticks, expired>> /\ Step("crash")

Next == Answer \/ Expire \/ Tick \/ Crash
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ run \in {"Asking", "Finished", "Failed"} /\ queued \in 0..Answers
          /\ due \in BOOLEAN /\ acked \in 0..sent /\ sent \in 0..Answers /\ ticks \in 0..Ticks
          /\ rows \in [{"answered", "timedOut", "finished", "failed"} -> 0..Answers]

\* The journal holds one outcome for an ask, and the run ends the way it says.
OneOutcome == /\ rows.answered + rows.timedOut <= 1
              /\ rows.finished = rows.answered /\ rows.failed = rows.timedOut
\* An acknowledged answer is lost only to a crash, or to a timeout that won.
AcknowledgedAnswerIsSettled ==
    acked > 0 /\ queued = 0 /\ ~crashed => rows.answered + rows.timedOut = 1
\* Until an outcome is in the journal the ask can still be answered.
OpenAskStaysAnswerable == (rows.answered + rows.timedOut = 0) <=> (run = "Asking")
\* The next tick settles a due ask.
DueAskSettles == (due /\ run = "Asking" /\ ticks < Ticks) ~> (run # "Asking" \/ ~due)
====
