---- MODULE ShutdownDrain ----
EXTENDS Naturals, Sequences, TLC

(* A shard stops after its queued commands. Every command was accepted, and each
   writes its rows into a journal queue of bounded room. Rows are written out
   before each command, so the backlog can be larger than the journal queue.
   A device fault can refuse one write-out; the operator then asks again. *)
CONSTANTS Room, MaxCommands
Rows == 0..Room
Queues == UNION {[1..n -> Rows] : n \in 0..MaxCommands}

VARIABLES start, queue, used, stored, applied, phase, faults
vars == <<start, queue, used, stored, applied, phase, faults>>

RECURSIVE Text(_)
Text(q) == IF Len(q) = 0 THEN "" ELSE ToString(Head(q)) \o Text(Tail(q))

Init == /\ queue \in Queues /\ used \in Rows /\ start = <<used, queue>>
        /\ stored = 0 /\ applied = 0 /\ phase = "Draining" /\ faults = 0

Row(ending) == PrintT("VBROW:" \o ToString(start[1]) \o "|" \o Text(start[2]) \o "|" \o ToString(faults')
                      \o "|" \o ending \o "|" \o ToString(applied') \o "|" \o ToString(stored') \o "|" \o ToString(Len(queue')))

(* Write out, then take the next command and append its rows. *)
Step ==
    /\ phase = "Draining" /\ Len(queue) > 0
    /\ stored' = stored + used
    /\ IF Head(queue) <= Room
       THEN used' = Head(queue) /\ applied' = applied + 1 /\ phase' = phase
       ELSE used' = 0 /\ applied' = applied /\ phase' = "Failed"
    /\ queue' = Tail(queue)
    /\ UNCHANGED <<start, faults>>
(* The write-out is refused before any command is taken. *)
Fault ==
    /\ phase = "Draining" /\ Len(queue) > 0 /\ used > 0 /\ faults = 0
    /\ faults' = 1 /\ phase' = "Failed"
    /\ UNCHANGED <<start, queue, used, stored, applied>>
    /\ Row("Failed")
AskAgain == /\ phase = "Failed" /\ phase' = "Draining"
            /\ UNCHANGED <<start, queue, used, stored, applied, faults>>
Stop == /\ phase = "Draining" /\ Len(queue) = 0 /\ phase' = "Stopped"
        /\ stored' = stored + used /\ used' = 0
        /\ UNCHANGED <<start, queue, applied, faults>>
        /\ Row("Stopped")

Next == Step \/ Fault \/ AskAgain \/ Stop \/ (phase = "Stopped" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step) /\ WF_vars(AskAgain) /\ WF_vars(Stop)

RECURSIVE Sum(_)
Sum(q) == IF Len(q) = 0 THEN 0 ELSE Head(q) + Sum(Tail(q))
TypeOK == /\ used \in Rows /\ phase \in {"Draining", "Failed", "Stopped"} /\ faults \in 0..1
          /\ applied \in 0..MaxCommands /\ stored \in 0..(Room * (MaxCommands + 1))
(* Every accepted command has run or is still queued, and so have its rows. *)
NoCommandIsLost == applied + Len(queue) = Len(start[2])
NoRowIsLost == stored + used + Sum(queue) = start[1] + Sum(start[2])
AllRanWhenStopped == phase = "Stopped" => applied = Len(start[2]) /\ used = 0
Stops == <>(phase = "Stopped")
====
