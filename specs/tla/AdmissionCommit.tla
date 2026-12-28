---- MODULE AdmissionCommit ----
EXTENDS Naturals, Sequences, TLC

\* The admission of run A on its way to the disk: the retained inputs (1 or 2) and
\* two rows. It is written at once, with or without a sync, or waits in the queue
\* beside a row of run B, which can also be written alone. The journal file is a
\* list of batches. A strict batch syncs the file, and so does closing it; after
\* a power loss only a beginning of the file is certain, and it holds at least
\* what was synced. A process that dies loses the queue.
\* TLC follows one shortest path into every state and prints every step out of it.
VARIABLES queue, file, synced, promised, path, reply
vars == <<queue, file, synced, promised, path, reply>>

Init == queue = <<>> /\ file = <<>> /\ synced = 0 /\ promised = {} /\ path = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Stored(f) == UNION {{f[i][j] : j \in DOMAIN f[i]} : i \in DOMAIN f}
Inputs(f) == IF "I1" \in Stored(f) THEN 1 ELSE IF "I2" \in Stored(f) THEN 2 ELSE 0
Bit(f, item) == IF item \in Stored(f) THEN 1 ELSE 0
Step(op) == /\ path' = Append(path, op)
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o reply' \o "|" \o ToString(Inputs(file'))
                      \o ToString(Bit(file', "a0") + Bit(file', "a1")) \o ToString(Bit(file', "b"))
                      \o "|" \o ToString(Len(queue')) \o "|" \o ToString(Len(file') - synced'))

Batch(group) == CASE group = "queue1" -> <<"I1", "a0", "a1">> [] group = "queue2" -> <<"I2", "a0", "a1">>
                  [] OTHER -> <<"b">>
\* A batch that is written past the queue. A strict one is answered after the sync.
Write(batch, strict) == /\ file' = Append(file, batch) /\ reply' = "Ok"
                        /\ synced' = (IF strict THEN Len(file') ELSE synced)
                        /\ promised' = (IF strict THEN Stored(file') ELSE promised)
Keep(why) == reply' = why /\ UNCHANGED <<file, synced, promised>>
\* The first writer decides which inputs run A has.
Admit(op, strict) == /\ UNCHANGED queue
                     /\ CASE Inputs(file) = 0 -> Write(Batch("queue1"), strict)
                          [] Inputs(file) = 1 -> Keep("Duplicate")
                          [] OTHER -> Keep("Mismatch")
                     /\ Step(op)
Alone(op, strict) == /\ UNCHANGED queue
                     /\ (IF "b" \in Stored(file) THEN Keep("Duplicate") ELSE Write(<<"b">>, strict))
                     /\ Step(op)
Send(group) == /\ Len(queue) < 2 /\ (\A i \in DOMAIN queue : queue[i] # group)
               /\ queue' = Append(queue, group) /\ Keep("Ok") /\ Step(group)
\* One group a flush. A group that is on the disk already is only taken off the
\* queue. Other inputs than those on the disk can never be written: the queue
\* stays as it is, and nothing behind that group gets out before a restart.
Blocked == \/ Head(queue) = "queue1" /\ Inputs(file) = 2
           \/ Head(queue) = "queue2" /\ Inputs(file) = 1
Flush == /\ queue # <<>>
         /\ IF Blocked THEN Keep("Mismatch") /\ UNCHANGED queue
            ELSE /\ queue' = Tail(queue)
                 /\ (IF Batch(Head(queue))[1] \in Stored(file) THEN Keep("Ok")
                     ELSE Write(Batch(Head(queue)), FALSE))
         /\ Step("flush")
Close == /\ synced' = Len(file) /\ promised' = Stored(file) /\ reply' = "Ok"
         /\ UNCHANGED <<queue, file>> /\ Step("close")
Refuse(op, enabled) == enabled /\ UNCHANGED queue /\ Keep("Failed") /\ Step(op)
\* What was in the queue makes no difference to the file, so one case of each is enough.
Lose(n) == /\ n <= Len(file) - synced /\ Len(queue) = (IF n = 0 THEN 2 ELSE 0)
           /\ file' = SubSeq(file, 1, Len(file) - n)
           /\ queue' = <<>> /\ reply' = "-" /\ UNCHANGED <<synced, promised>>
           /\ Step("lose" \o ToString(n))
Next == \/ Admit("plain1", FALSE) \/ Admit("strict1", TRUE) \/ Alone("now", FALSE) \/ Alone("sync", TRUE)
        \/ (\E group \in {"queue1", "queue2", "row"} : Send(group)) \/ Flush \/ Close
        \/ Refuse("refuse-plain1", Inputs(file) = 0) \/ Refuse("refuse-sync", "b" \notin Stored(file))
        \/ Refuse("refuse-flush", queue # <<>> /\ ~Blocked) \/ Refuse("refuse-close", TRUE)
        \/ (file # <<>> /\ \E n \in 0..2 : Lose(n))
Spec == Init /\ [][Next]_vars
Seen == <<queue, file, synced, promised>>

TypeOK == Len(queue) <= 2 /\ synced \in 0..Len(file) /\ promised \subseteq {"I1", "I2", "a0", "a1", "b"}
\* A run that is found after a crash is found with its inputs, and inputs without
\* their run do not exist.
Together == /\ "a0" \in Stored(file) <=> "a1" \in Stored(file)
            /\ "a0" \in Stored(file) <=> Inputs(file) # 0
\* A promise is made only behind the sync that covers it. The replay asks production
\* after every step how many batches are not synced.
PromisesAreSynced == promised \subseteq Stored(SubSeq(file, 1, synced))
\* What was acknowledged behind a sync outlives a power loss.
PromisesSurvive == promised \subseteq Stored(file)
\* Inputs that anyone can read are never exchanged for others.
InputsNeverChange == [][Inputs(file) # 0 /\ Inputs(file') # 0 => Inputs(file') = Inputs(file)]_vars
====
