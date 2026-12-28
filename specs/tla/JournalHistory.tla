---- MODULE JournalHistory ----
(* The rows of one run in the journal. A run that a server serves writes some rows for
   each piece of work, and ends when one more piece might not leave room for the ending.
   A run that nobody serves gets rows from any writer, at any place that writer believes
   to be the next one. A start reads at most Limit rows of a run, from the first one on
   and without a hole, and recovers no run with more. *)
EXTENDS Naturals, FiniteSets, Sequences, TLC

CONSTANTS Limit, Serving, Ending
ASSUME Serving > 0 /\ Ending > 0 /\ Limit >= Serving + Ending

VARIABLES rows, run
vars == <<rows, run>>

Held == Cardinality(rows)
Seqs == 0..(Limit + 1)

Init == rows = {} /\ run \in {"Served", "Open"}

(* Production: shard/history_room.rs `may_serve`. *)
MayServe == Held + Serving + Ending <= Limit

(* Production: journal/append_place.rs `continues` and `has_room`, after the check for
   a row that is there already. *)
Verdict(seq) ==
    CASE seq \in rows -> "Duplicate"
      [] seq \notin rows /\ seq > 0 /\ seq - 1 \notin rows -> "Gap"
      [] seq \notin rows /\ (seq = 0 \/ seq - 1 \in rows) /\ seq >= Limit -> "Full"
      [] OTHER -> "Taken"

Grow(n) == rows' = rows \cup (Held..(Held + n - 1))

Serve ==
    /\ run = "Served" /\ MayServe
    /\ PrintT("VBROW:Serve|" \o ToString(Held) \o "|yes")
    /\ \E n \in 1..Serving : Grow(n)
    /\ UNCHANGED run

End ==
    /\ run = "Served" /\ ~MayServe
    /\ PrintT("VBROW:Serve|" \o ToString(Held) \o "|no")
    /\ \E n \in 1..Ending : Grow(n)
    /\ run' = "Failed"

Offer(seq) ==
    /\ run = "Open"
    /\ PrintT("VBROW:Offer|" \o ToString(Held) \o "|" \o ToString(seq) \o "|" \o Verdict(seq))
    /\ rows' = IF Verdict(seq) = "Taken" THEN rows \cup {seq} ELSE rows
    /\ UNCHANGED run

Next == Serve \/ End \/ \E seq \in Seqs : Offer(seq)
Spec == Init /\ [][Next]_vars /\ WF_vars(Serve) /\ WF_vars(End)

TypeOK == rows \subseteq Nat /\ run \in {"Served", "Open", "Failed"}

(* What a replay needs, whoever wrote the rows. *)
NoHole == \A seq \in rows : \A below \in 0..seq : below \in rows
OneStartReadsAll == Held <= Limit

(* A run that is served can be ended at any moment. *)
AlwaysEndable == run = "Served" => Held + Ending <= Limit

(* A run that never stops by itself does not stay for ever. *)
Ends == run = "Served" ~> run = "Failed"
====
