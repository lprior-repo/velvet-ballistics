---- MODULE QueueCrash ----
EXTENDS Naturals, Sequences

\* One writer, three submitted groups, flush limit one row. The first
\* pending group can exceed that limit (selected_flush_len). Row numbers
\* stand for distinct keys with immutable payloads. A commit is atomic
\* and survives process exit. No disk faults or competing writes.
Groups == << <<1>>, <<2, 3>>, <<4>> >>
Rows == <<1, 2, 3, 4>>
End == Len(Groups) + 1
RangeOf(s) == {s[i] : i \in DOMAIN s}

VARIABLES committed, cursor, phase, crashes
vars == <<committed, cursor, phase, crashes>>

Init ==
    /\ committed = <<>>
    /\ cursor = 1
    /\ phase = "Pending"
    /\ crashes = 0

\* On replay, rows already committed match exactly and are skipped.
Commit ==
    /\ phase = "Pending"
    /\ cursor < End
    /\ LET batch == Groups[cursor] IN
        committed' = committed \o SelectSeq(batch, LAMBDA row : row \notin RangeOf(committed))
    /\ phase' = "Committed"
    /\ UNCHANGED <<cursor, crashes>>

Retire ==
    /\ phase = "Committed"
    /\ cursor' = cursor + 1
    /\ phase' = IF cursor' = End THEN "Done" ELSE "Pending"
    /\ UNCHANGED <<committed, crashes>>

\* The caller can lose the acknowledgement even after a successful commit.
\* Committed is before acknowledgement. Earlier acknowledgements leave
\* the next group Pending. The final acknowledgement leaves Done, where
\* a crash can still trigger resubmission of the entire sequence.
Crash ==
    /\ phase \in {"Pending", "Committed", "Done"}
    /\ crashes < 2
    /\ crashes' = crashes + 1
    /\ phase' = "Down"
    /\ cursor' = 1
    /\ UNCHANGED committed

Restart ==
    /\ phase = "Down"
    /\ phase' = "Pending"
    /\ UNCHANGED <<committed, crashes, cursor>>

Progress == Commit \/ Retire \/ Restart
Next == Progress \/ Crash \/ (phase = "Done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Progress)

TypeOK ==
    /\ committed \in Seq(1..4)
    /\ cursor \in 1..End
    /\ phase \in {"Pending", "Committed", "Down", "Done"}
    /\ crashes \in 0..2

NoDuplicates ==
    \A i, j \in DOMAIN committed : committed[i] = committed[j] => i = j

AtomicPrefix ==
    /\ Len(committed) \in {0, 1, 3, 4}
    /\ committed = SubSeq(Rows, 1, Len(committed))

AcknowledgedRowsCommitted ==
    \A i \in 1..(cursor - 1) : RangeOf(Groups[i]) \subseteq RangeOf(committed)

FinishedCorrectly == (phase = "Done") => (cursor = End /\ committed = Rows)

PrefixMonotonic ==
    [][Len(committed') >= Len(committed) /\
       SubSeq(committed', 1, Len(committed)) = committed]_vars

\* After the last crash, recovery must finish even if Done was seen before.
EventuallyFinished == <>[](phase = "Done")
====
