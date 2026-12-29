---- MODULE RunCheckpoint ----
\* A checkpoint of one run is a shortcut over the journal. The server folds durable rows
\* into an image, stores it beside the journal and goes on; a start takes the newest image
\* that fits the journal and folds only the rows behind it. Crash rows project the first interrupted write onto real pause boundaries.
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANTS MaxRows, Every, MaxCrashes
\* rows: what the run wrote. synced: how many of them no crash can take.
\* store: the two places for images. job: the image the server is working on.
\* from, used: which image the last start took, and in what condition it was.
\* restored: the operator put back an older copy of the journal. hurt: an image rotted.
VARIABLES rows, synced, store, job, up, mem, saved, from, used, crashes, restored, hurt
vars == <<rows, synced, store, job, up, mem, saved, from, used, crashes, restored, hurt>>

Kinds == {"Start", "Step", "Open", "Settle"}
Fresh == [done |-> 0, issued |-> 0, open |-> 0, busy |-> FALSE]
None == [seq |-> 0, image |-> Fresh, prefix |-> <<>>, state |-> "None"]

\* How the engine and the replay read one row. "Open" stands for whatever a run can wait
\* for: a deadline, a retry, a question, an action, a page, a lane.
After(s, kind, seq) ==
    CASE kind = "Start"  -> [s EXCEPT !.busy = TRUE]
      [] kind = "Step"   -> [s EXCEPT !.busy = FALSE, !.done = @ + 1]
      [] kind = "Open"   -> [s EXCEPT !.busy = FALSE, !.issued = @ + 1, !.open = seq]
      [] kind = "Settle" -> [s EXCEPT !.done = @ + 1, !.open = 0]
RECURSIVE Fold(_, _, _)
Fold(s, first, last) ==
    IF first > last THEN s ELSE Fold(After(s, rows[first], first), first + 1, last)

\* The image has no place for a step that is only half done.
Image(s) == [s EXCEPT !.busy = FALSE]
PausedAt(n) == n > 0 /\ rows[n] # "Start"
Newest(places) == CHOOSE p \in places : \A q \in places : store[q].seq <= store[p].seq
Max2(a, b) == IF a > b THEN a ELSE b

Init ==
    /\ rows = <<>> /\ synced = 0 /\ store = [p \in 1..2 |-> None] /\ job = None
    /\ up = TRUE /\ mem = Fresh /\ saved = 0 /\ from = 0 /\ used = "None"
    /\ crashes = 0 /\ restored = FALSE /\ hurt = FALSE

Row(kind) ==
    /\ up /\ Len(rows) < MaxRows
    /\ CASE kind = "Start" -> ~mem.busy /\ mem.open = 0 /\ Len(rows) + 1 < MaxRows
         [] kind = "Settle" -> mem.open > 0
         [] OTHER -> mem.busy
    /\ rows' = Append(rows, kind)
    /\ mem' = After(mem, kind, Len(rows) + 1)
    /\ UNCHANGED <<synced, store, job, up, saved, from, used, crashes, restored, hurt>>
Write == \E kind \in Kinds : Row(kind)

Sync ==
    /\ up /\ synced < Len(rows) /\ synced' = Len(rows)
    /\ UNCHANGED <<rows, store, job, up, mem, saved, from, used, crashes, restored, hurt>>

\* The run writes on while the server works on the image.
Begin ==
    /\ up /\ job.state = "None"
    /\ \E n \in 1..synced :
        /\ PausedAt(n) /\ n >= saved + Every
        /\ \A m \in (n + 1)..synced : ~PausedAt(m)
        /\ job' = [seq |-> n, image |-> Image(Fold(Fresh, 1, n)),
                   prefix |-> SubSeq(rows, 1, n), state |-> "Good"]
    /\ UNCHANGED <<rows, synced, store, up, mem, saved, from, used, crashes, restored, hurt>>
\* A new image takes the place of the older of the two.
Place == Newest({p \in 1..2 : \A q \in 1..2 : store[p].seq <= store[q].seq})
Commit ==
    /\ up /\ job.state = "Good"
    /\ store' = [store EXCEPT ![Place] = job]
    /\ saved' = job.seq /\ job' = None
    /\ UNCHANGED <<rows, synced, up, mem, from, used, crashes, restored, hurt>>

SamePrefix(c, log) == \A i \in 1..c.seq : i <= Len(log) => c.prefix[i] = log[i]
Fits(c, log) == c.state = "Good" /\ c.seq <= Len(log) /\ SamePrefix(c, log)
Pick(slots, log) ==
    LET good == {p \in 1..2 : Fits(slots[p], log)}
    IN IF good = {} THEN None ELSE slots[CHOOSE p \in good :
        \A q \in good : slots[q].seq <= slots[p].seq]

\* Project first-crash paths without independent rot onto ordered pause numbers.
\* Older writes than saved cannot affect this cut: saved fits every retained log.
Trace(cut) ==
    IF crashes = 0 /\ ~hurt /\ job.state = "Good" THEN
        PrintT("VBROW:" \o cut \o "|" \o ToString(saved) \o "|" \o ToString(job.seq)
               \o "|" \o ToString(Len(rows')) \o "|" \o ToString(Pick(store', rows').seq))
    ELSE TRUE

CrashCut(cut) ==
    /\ up /\ crashes < MaxCrashes /\ crashes' = crashes + 1 /\ up' = FALSE
    /\ \E kept \in synced..Len(rows) : rows' = SubSeq(rows, 1, kept) /\ synced' = kept
    /\ cut = "Lost" \/ job.state = "Good"
    /\ CASE cut = "Lost" -> store' = store
         [] cut = "Whole" -> store' = [store EXCEPT ![Place] = job]
         [] cut = "Torn" -> store' = [store EXCEPT ![Place] = [job EXCEPT !.state = "Torn"]]
    /\ Trace(cut)
    /\ job' = None /\ mem' = Fresh /\ saved' = 0 /\ from' = 0 /\ used' = "None"
    /\ UNCHANGED <<restored, hurt>>
Crash == CrashCut("Lost") \/ CrashCut("Whole") \/ CrashCut("Torn")
Rot ==
    /\ ~hurt /\ hurt' = TRUE
    /\ \E p \in 1..2 : store[p].state = "Good" /\ store' = [store EXCEPT ![p].state = "Torn"]
    /\ UNCHANGED <<rows, synced, job, up, mem, saved, from, used, crashes, restored>>
PutBack ==
    /\ ~up /\ ~restored /\ restored' = TRUE
    /\ \E kept \in 0..Len(rows) : rows' = SubSeq(rows, 1, kept) /\ synced' = kept
    /\ UNCHANGED <<store, job, up, mem, saved, from, used, crashes, hurt>>

Restart(c) ==
    /\ ~up /\ up' = TRUE
    /\ mem' = Fold(c.image, c.seq + 1, Len(rows))
    /\ from' = c.seq /\ used' = c.state /\ saved' = c.seq
    /\ UNCHANGED <<rows, synced, store, job, crashes, restored, hurt>>
Restore == Pick(store, rows) # None /\ Restart(Pick(store, rows))
FullReplay == Pick(store, rows) = None /\ Restart(None)
Start == Restore \/ FullReplay

\* Independent of Pick: no shortcut across a fork, no unnecessary full replay.
BestAvailable == [][(~up /\ up') =>
    /\ (from' = 0 \/ \E p \in 1..2 : store[p].seq = from' /\ store[p].state = "Good"
                                /\ store[p].prefix = SubSeq(rows, 1, from'))
    /\ \A p \in 1..2 : LET c == store[p] IN
         (c.state = "Good" /\ c.seq <= Len(rows) /\ c.prefix = SubSeq(rows, 1, c.seq))
         => c.seq <= from']_vars

Over == Len(rows) = MaxRows \/ (Len(rows) + 1 = MaxRows /\ ~mem.busy /\ mem.open = 0)
Next == Write \/ Sync \/ Begin \/ Commit \/ Crash \/ Rot \/ PutBack \/ Start
        \/ (up /\ Over /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
        /\ WF_vars(Write) /\ WF_vars(Sync) /\ WF_vars(Begin) /\ WF_vars(Commit) /\ WF_vars(Start)

TypeOK ==
    /\ rows \in Seq(Kinds) /\ Len(rows) <= MaxRows /\ synced \in 0..Len(rows)
    /\ up \in BOOLEAN /\ restored \in BOOLEAN /\ hurt \in BOOLEAN
    /\ saved \in 0..MaxRows /\ from \in 0..MaxRows /\ crashes \in 0..MaxCrashes
    /\ job.state \in {"None", "Good"} /\ used \in {"None", "Good", "Torn"}
    /\ \A p \in 1..2 : store[p].state \in {"None", "Good", "Torn"}

\* What the journal says, counted from the rows and not folded.
Of(kind) == {i \in 1..Len(rows) : rows[i] = kind}
Unsettled == {i \in Of("Open") : \A j \in Of("Settle") : j < i}
SameAsFullReplay == up =>
    /\ mem.done = Cardinality(Of("Step")) + Cardinality(Of("Settle"))
    /\ mem.issued = Cardinality(Of("Open"))
    /\ IF Unsettled = {} THEN mem.open = 0 ELSE mem.open \in Unsettled
    /\ mem.busy = (Len(rows) \in Of("Start"))
\* No start skips a row that is not there, and the server stores no image that a crash
\* could make newer than the journal. Only an older copy of the journal can do that.
NeverNewerThanTheJournal ==
    /\ from <= Len(rows)
    /\ restored \/ \A p \in 1..2 : store[p].state = "Good" => store[p].seq <= synced
\* A bad image is never used, and whatever the images look like, the run can start.
DamageFallsBack == used # "Torn" /\ (~up => ENABLED Start)

\* The run gets to its end, and unless somebody touched the files, a start then has at
\* most Every rows and one behind an image to read.
Reached == <>(up /\ Over)
ShortTail == <>[](restored \/ hurt \/ \E p \in 1..2 :
                    store[p].state = "Good" /\ store[p].seq + Every + 1 >= Len(rows))
====
