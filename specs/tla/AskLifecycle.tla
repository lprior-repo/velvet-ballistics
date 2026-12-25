---- MODULE AskLifecycle ----
EXTENDS Naturals, Sequences, TLC

\* One run that stands at an Ask with a timeout, on a strict journal. A client
\* answers, the deadline passes, the shard ticks, the server crashes and recovers.
\* An answer is acknowledged when it is queued; the tick writes it. Of a queued
\* answer and a due timer either may be served first, so both orders are allowed.
\* After a restart the deadline either stands or is counted again from the start.
Answers == 2
Crashes == 1

VARIABLES run, queued, due, acked, rows, crashes, idle, path, reply
vars == <<run, queued, due, acked, rows, crashes, idle, path, reply>>

Init == /\ run = "Asking" /\ queued = 0 /\ due = FALSE /\ acked = 0
        /\ rows = [answered |-> 0, timedOut |-> 0, finished |-> 0, failed |-> 0]
        /\ crashes = 0 /\ idle = FALSE /\ path = "" /\ reply = "-"

Open(state) == IF state = "Asking" THEN "open" ELSE "closed"
Step(op) ==
    /\ path' = (IF path = "" THEN op ELSE path \o "," \o op)
    /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o Open(run') \o "|"
              \o ToString(rows'.answered) \o ToString(rows'.timedOut)
              \o ToString(rows'.finished) \o ToString(rows'.failed))

Sent == acked + (IF reply = "Refused" THEN 1 ELSE 0)
Answer == /\ Sent < Answers /\ reply # "Refused"
          /\ IF run = "Asking"
             THEN reply' = "Accepted" /\ queued' = queued + 1 /\ acked' = acked + 1
             ELSE reply' = "Refused" /\ UNCHANGED <<queued, acked>>
          /\ UNCHANGED <<run, due, rows, crashes, idle>> /\ Step("answer")
Expire == /\ run = "Asking" /\ ~due /\ due' = TRUE /\ reply' = "-"
          /\ UNCHANGED <<run, queued, acked, rows, crashes, idle>> /\ Step("expire")

ServeAnswer == /\ queued > 0 /\ queued' = queued - 1
               /\ IF run = "Asking"
                  THEN /\ run' = "Finished"
                       /\ rows' = [rows EXCEPT !.answered = @ + 1, !.finished = @ + 1]
                  ELSE UNCHANGED <<run, rows>>
               /\ UNCHANGED due
ServeTimer == /\ due /\ run = "Asking" /\ run' = "Failed" /\ due' = FALSE
              /\ rows' = [rows EXCEPT !.timedOut = @ + 1, !.failed = @ + 1]
              /\ UNCHANGED queued
\* One tick with nothing to serve: the engine may have taken the other order.
ServeNothing == /\ ~idle /\ queued = 0 /\ ~(due /\ run = "Asking") /\ idle' = TRUE
                /\ UNCHANGED <<run, rows, due, queued>>
Tick == /\ ((ServeAnswer \/ ServeTimer) /\ UNCHANGED idle) \/ ServeNothing
        /\ reply' = "Ok" /\ UNCHANGED <<acked, crashes>> /\ Step("tick")

\* The queue and the acknowledgements in it are lost. The ask, its ticket and its
\* rows come back from the journal.
Crash == /\ crashes < Crashes /\ crashes' = crashes + 1
         /\ queued' = 0 /\ due' \in {due, FALSE}
         /\ reply' = (IF run = "Asking" THEN "Recovered" ELSE "Over")
         /\ UNCHANGED <<run, acked, rows, idle>> /\ Step("crash")

Next == Answer \/ Expire \/ Tick \/ Crash
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ run \in {"Asking", "Finished", "Failed"} /\ queued \in 0..Answers
          /\ due \in BOOLEAN /\ acked \in 0..Answers /\ crashes \in 0..Crashes
          /\ rows \in [{"answered", "timedOut", "finished", "failed"} -> 0..Answers]

\* The journal holds one outcome for an ask, and the run ends the way it says.
OneOutcome == /\ rows.answered + rows.timedOut <= 1
              /\ rows.finished = rows.answered /\ rows.failed = rows.timedOut
\* An acknowledged answer is lost only to a crash, or to a timeout that won.
AcknowledgedAnswerIsSettled ==
    acked > 0 /\ queued = 0 /\ crashes = 0 => rows.answered + rows.timedOut = 1
\* Until an outcome is in the journal the ask can still be answered.
OpenAskStaysAnswerable == (rows.answered + rows.timedOut = 0) <=> (run = "Asking")
\* A due ask does not wait for ever.
DueAskSettles == (due /\ run = "Asking") ~> (run # "Asking" \/ ~due)
====
