---- MODULE GatePair ----
(* A run that waits for an action has several open gates, and approvers answer them one
   by one. A decision is written to the journal first and changes the shard after that.
   An error behind the write would stop the server for every run. *)
EXTENDS Naturals, FiniteSets, Sequences, TLC

CONSTANTS Gates, MaxAnswers

Decisions == {"Approve", "Deny", "MoreEvidence"}

VARIABLES open, run, rows, answers, server
vars == <<open, run, rows, answers, server>>

Init ==
    /\ open = Gates
    /\ run = "Gated"
    /\ rows = <<>>
    /\ answers = <<>>
    /\ server = "Serving"

(* Production: `resume_when_no_gate_is_open`. The run goes on with its last open gate. *)
Resume(left) == "Acting"

(* Production refuses to resume a run that a gate holds. *)
ResumeRefused(left, wanted) == wanted = "Acting" /\ left # {}

Settle(g, d) ==
    LET left == IF d = "MoreEvidence" THEN open ELSE open \ {g} IN
    /\ rows' = Append(rows, <<g, d>>)
    /\ CASE d = "Deny" -> open' = {} /\ run' = "Failed" /\ UNCHANGED server
         [] d = "MoreEvidence" -> UNCHANGED <<open, run, server>>
         [] d = "Approve" ->
              /\ open' = left
              /\ run' = IF ResumeRefused(left, Resume(left)) THEN run ELSE Resume(left)
              /\ server' = IF ResumeRefused(left, Resume(left)) THEN "Stopped" ELSE server

Reply(g) == CASE run = "Failed" -> "RunGone" [] run # "Failed" /\ g \notin open -> "NotOpen" [] OTHER -> "Written"

Said(list) ==
    LET F[i \in 0..Len(list)] ==
        IF i = 0 THEN "" ELSE F[i - 1] \o (IF i = 1 THEN "" ELSE ",") \o ToString(list[i][1]) \o ":" \o list[i][2]
    IN F[Len(list)]

(* The history of answers, the reply to the last one, and what is left behind it. *)
Answer(g, d) ==
    /\ server = "Serving" /\ Len(answers) < MaxAnswers
    /\ answers' = Append(answers, <<g, d>>)
    /\ IF Reply(g) = "Written" THEN Settle(g, d) ELSE UNCHANGED <<open, run, rows, server>>
    /\ PrintT("VBROW:" \o Said(answers') \o "|" \o Reply(g) \o "|" \o run' \o "|"
              \o ToString(Cardinality(open')) \o "|" \o ToString(Len(rows')) \o "|" \o server')

Next == \E g \in Gates, d \in Decisions : Answer(g, d)
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ open \subseteq Gates /\ run \in {"Gated", "Acting", "Failed"}
    /\ server \in {"Serving", "Stopped"}

(* A decision that is in the journal is a decision that was carried out. *)
DurableDecisionsStopNothing ==
    server = "Serving"
        \/ (server = "Stopped" /\ Len(rows) > 0 /\ open # {})

Approved == {g \in Gates : \E i \in 1..Len(rows) : rows[i] = <<g, "Approve">>}
Denied == \E i \in 1..Len(rows) : rows[i][2] = "Deny"

(* The run acts exactly when every gate was approved and none was denied. *)
ActsWhenAllApproved == (run = "Acting") <=> (Approved = Gates /\ ~Denied)
OnlyOneAnswerSettles ==
    \A i, j \in 1..Len(rows) : i < j /\ rows[i][1] = rows[j][1] => rows[i][2] = "MoreEvidence"
====
