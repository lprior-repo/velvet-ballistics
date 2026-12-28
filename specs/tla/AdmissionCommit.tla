---- MODULE AdmissionCommit ----
EXTENDS Naturals, Sequences, TLC

\* The admission of run A on its way to the disk: the retained inputs (1 or 2) and
\* two rows. It is written at once, with or without a sync, or waits in the queue
\* beside a row of run B. The journal file is a list of batches. A strict batch
\* syncs the file; after a power loss only a beginning of the file is certain,
\* and it holds at least what was synced. A process that dies loses the queue.

\* TLC follows one shortest path into every state and prints every step out of it.
VARIABLES queue, file, synced, promised, path, reply
vars == <<queue, file, synced, promised, path, reply>>

Init == queue = <<>> /\ file = <<>> /\ synced = 0 /\ promised = 0 /\ path = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Holds(f, item) == \E i \in DOMAIN f : \E j \in DOMAIN f[i] : f[i][j] = item
Inputs(f) == IF Holds(f, "I1") THEN 1 ELSE IF Holds(f, "I2") THEN 2 ELSE 0
Bit(f, item) == IF Holds(f, item) THEN 1 ELSE 0
Step(op) == /\ path' = Append(path, op)
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o reply' \o "|" \o ToString(Inputs(file'))
                      \o ToString(Bit(file', "a0") + Bit(file', "a1")) \o ToString(Bit(file', "b"))
                      \o "|" \o ToString(Len(queue')))

Batch(k) == IF k = 1 THEN <<"I1", "a0", "a1">> ELSE <<"I2", "a0", "a1">>
\* The first writer decides which inputs run A has.
Direct(op, k, strict) ==
    /\ UNCHANGED queue
    /\ IF Inputs(file) = 0
       THEN /\ file' = Append(file, Batch(k)) /\ reply' = "Ok"
            /\ synced' = (IF strict THEN Len(file') ELSE synced)
            /\ promised' = (IF strict THEN k ELSE promised)
       ELSE /\ reply' = (IF Inputs(file) = k THEN "Duplicate" ELSE "Mismatch")
            /\ UNCHANGED <<file, synced, promised>>
    /\ Step(op)
Send(op, group) == /\ Len(queue) < 2 /\ (\A i \in DOMAIN queue : queue[i] # group) /\ queue' = Append(queue, group) /\ reply' = "Ok"
                   /\ UNCHANGED <<file, synced, promised>> /\ Step(op)
\* One group a flush. A group that is on the disk already is only taken off the
\* queue. Other inputs than those on the disk can never be written: the queue
\* stays as it is, and nothing behind that group gets out before a restart.
Flush ==
    /\ queue # <<>> /\ LET k == Head(queue) IN
       IF k # 3 /\ Inputs(file) \notin {0, k}
       THEN reply' = "Mismatch" /\ UNCHANGED <<queue, file>>
       ELSE /\ queue' = Tail(queue) /\ reply' = "Ok"
            /\ file' = (IF k = 3 THEN (IF Holds(file, "b") THEN file ELSE Append(file, <<"b">>))
                        ELSE IF Inputs(file) = k THEN file ELSE Append(file, Batch(k)))
    /\ UNCHANGED <<synced, promised>> /\ Step("flush")
Refuse(op, enabled) == /\ enabled /\ reply' = "Failed"
                       /\ UNCHANGED <<queue, file, synced, promised>> /\ Step(op)
Lose(n) == /\ n <= Len(file) - synced /\ file' = SubSeq(file, 1, Len(file) - n)
           /\ queue' = <<>> /\ reply' = "-" /\ UNCHANGED <<synced, promised>>
           /\ Step("lose" \o ToString(n))
Seen == <<queue, file, synced, promised>>
Next == \/ Direct("plain1", 1, FALSE) \/ Direct("strict1", 1, TRUE)
        \/ Send("queue1", 1) \/ Send("queue2", 2) \/ Send("row", 3) \/ Flush
        \/ Refuse("refuse-plain1", Inputs(file) = 0) \/ Refuse("refuse-flush", queue # <<>> /\ (Head(queue) = 3 \/ Inputs(file) \in {0, Head(queue)}))
        \/ (file # <<>> /\ \E n \in 0..2 : Lose(n))
Spec == Init /\ [][Next]_vars

TypeOK == /\ Len(queue) <= 2 /\ synced \in 0..Len(file) /\ promised \in 0..1
\* A run that is found after a crash is found with its inputs, and inputs without
\* their run do not exist.
Together == /\ Holds(file, "a0") <=> Holds(file, "a1")
            /\ Holds(file, "a0") <=> Inputs(file) # 0
\* An acknowledged strict admission outlives a power loss.
StrictSurvives == promised # 0 => Inputs(file) = promised
\* Inputs that anyone can read are never exchanged for others.
InputsNeverChange == [][Inputs(file) # 0 /\ Inputs(file') # 0 => Inputs(file') = Inputs(file)]_vars
====
