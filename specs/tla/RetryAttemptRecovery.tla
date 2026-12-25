---- MODULE RetryAttemptRecovery ----
EXTENDS Naturals, Sequences, TLC

(* A two-action run that an operator may retry. Every action below commits one
   journal batch, and the process may die after any of them. `truth` is the
   state the live engine held when it committed the last batch. *)
CONSTANTS Steps, Attempts, Crashes
VARIABLES journal, up, truth, trace, crashes
vars == <<journal, up, truth, trace, crashes>>

Idle == [step |-> 0, attempt |-> 0]
Fresh == [attempt |-> 1, phase |-> "Open", pc |-> 1, pending |-> Idle]
Refused == [Fresh EXCEPT !.phase = "Refused"]
Rewound(s, step) == [s EXCEPT !.pc = step, !.pending = Idle, !.phase = "Granted"]

(* The attempt a step may start in: the current one, or the one granted. *)
Authority(s) == CASE s.phase = "Open" -> s.attempt [] s.phase = "Granted" -> s.attempt + 1
                  [] OTHER -> 0
(* Rows of a retried attempt carry that attempt. *)
Label(attempt) == attempt

Apply(s, row) ==
  CASE row.kind = "Started" /\ row.attempt = Authority(s) /\ row.step = s.pc /\ s.pending = Idle ->
         [s EXCEPT !.attempt = row.attempt, !.phase = "Open"]
    [] row.kind = "Scheduled" /\ s.phase = "Open" /\ s.pending = Idle /\ row.step = s.pc
         /\ row.attempt = s.attempt ->
         [s EXCEPT !.pending = [step |-> row.step, attempt |-> row.attempt]]
    [] row.kind = "Completed" /\ s.pending.step = row.step /\ row.attempt = s.attempt ->
         [s EXCEPT !.pending = Idle, !.pc = row.step + 1,
                   !.phase = IF row.step = Steps THEN "Finished" ELSE "Open"]
    [] row.kind = "RunFailed" /\ s.pending.step = row.step /\ row.attempt = s.attempt ->
         [s EXCEPT !.pending = Idle, !.phase = "Failed"]
    [] row.kind = "Checkpoint" /\ s.phase = "Failed" /\ row.attempt = s.attempt + 1
         /\ row.saved = Rewound(s, row.step) -> row.saved
    [] OTHER -> Refused

RECURSIVE Replay(_)
Replay(rows) == IF rows = <<>> THEN Fresh
                ELSE Apply(Replay(SubSeq(rows, 1, Len(rows) - 1)), rows[Len(rows)])

Last == IF journal = <<>> THEN [kind |-> "None"] ELSE journal[Len(journal)]
Terminal == truth.phase \in {"Finished", "Failed", "Granted"}
Row(kind, step, attempt) == [kind |-> kind, step |-> step, attempt |-> attempt]
Commit(rows, state, letter) ==
  /\ journal' = journal \o rows /\ truth' = state
  /\ trace' = trace \o letter /\ UNCHANGED crashes

Init == journal = <<>> /\ up = TRUE /\ truth = Fresh /\ trace = "" /\ crashes = 0

(* `up` holds while a process drives the run in the attempt it may use. *)
Dispatch == /\ up /\ truth.phase \in {"Open", "Granted"} /\ truth.pending = Idle
            /\ LET a == Authority(truth) IN
               Commit(<<Row("Started", truth.pc, a), Row("Scheduled", truth.pc, a)>>,
                      [truth EXCEPT !.attempt = a, !.phase = "Open",
                                    !.pending = [step |-> truth.pc, attempt |-> a]],
                      "D" \o ToString(truth.pc) \o "@" \o ToString(a) \o " ")
            /\ UNCHANGED up
Complete == /\ up /\ truth.pending # Idle
            /\ LET s == truth.pending.step IN
               Commit(<<Row("Completed", s, Label(truth.attempt))>>,
                      [truth EXCEPT !.pending = Idle, !.pc = s + 1,
                                    !.phase = IF s = Steps THEN "Finished" ELSE "Open"], "C ")
            /\ UNCHANGED up
Fail == /\ up /\ truth.pending # Idle
        /\ Commit(<<Row("RunFailed", truth.pending.step, truth.attempt)>>,
                  [truth EXCEPT !.pending = Idle, !.phase = "Failed"], "F ")
        /\ UNCHANGED up
(* The checkpoint is a batch of its own. The failed run then leaves the process. *)
Capture == /\ up /\ truth.phase = "Failed"
           /\ LET saved == Rewound(truth, Last.step) IN
              Commit(<<Row("Checkpoint", Last.step, truth.attempt + 1) @@ [saved |-> saved]>>,
                     saved, "K ")
           /\ up' = FALSE
Crash == /\ up /\ truth.phase # "Finished" /\ crashes < Crashes /\ journal # <<>>
         /\ up' = FALSE /\ crashes' = crashes + 1 /\ trace' = trace \o "X "
         /\ UNCHANGED <<journal, truth>>
(* Recovery installs what the journal replays to. It refuses a terminal run. *)
Recover == /\ ~up /\ ~Terminal
           /\ LET s == Replay(journal) IN
              /\ truth' = s /\ up' = (s.phase # "Refused")
              /\ trace' = trace \o "V" \o ToString(s.pc) \o "@" \o ToString(s.attempt)
                            \o (IF s.pending = Idle THEN "- " ELSE "+ ")
           /\ UNCHANGED <<journal, crashes>>
(* Only the operator consumes a checkpoint. *)
Retry == /\ ~up /\ truth.phase = "Granted" /\ truth.attempt < Attempts
         /\ truth' = Last.saved /\ up' = TRUE /\ trace' = trace \o "R "
         /\ UNCHANGED <<journal, crashes>>

Over == \/ truth.phase \in {"Finished", "Refused"}
        \/ ~up /\ truth.phase = "Failed"
        \/ ~up /\ truth.phase = "Granted" /\ truth.attempt = Attempts
Settled == /\ Over /\ UNCHANGED vars
           /\ (crashes < 2 => PrintT("VBROW:" \o trace \o "|" \o truth.phase))
Next == Dispatch \/ Complete \/ Fail \/ Capture \/ Crash \/ Recover \/ Retry \/ Settled
Spec == Init /\ [][Next]_vars /\ WF_vars(Dispatch \/ Complete \/ Fail \/ Capture \/ Recover \/ Retry)

TypeOK == /\ up \in BOOLEAN /\ crashes \in 0..Crashes
          /\ truth.phase \in {"Open", "Failed", "Granted", "Finished", "Refused"}
          /\ truth.attempt \in 1..Attempts /\ truth.pc \in 1..(Steps + 1)
(* What a new process would recover is what the last one held. *)
RecoveredIsLive == Replay(journal) = truth
(* Every step starts in the attempt that the checkpoints before it grant. *)
Granted(i) == Len(SelectSeq(SubSeq(journal, 1, i), LAMBDA r: r.kind = "Checkpoint"))
NoStaleAttempt == \A i \in 1..Len(journal) :
  journal[i].kind \in {"Started", "Scheduled"} => journal[i].attempt = 1 + Granted(i)
(* A dispatched action is settled before its step is dispatched again. *)
OneTicket == \A i, j \in 1..Len(journal) :
  (i < j /\ journal[i].kind = "Scheduled" /\ journal[j].kind = "Scheduled") =>
    \E k \in i..j : journal[k].kind \in {"Completed", "RunFailed"} /\ journal[k].step = journal[i].step
Progress == <>Over
====
