---- MODULE SubmissionCommit ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* How a workflow and a run of it get into the store. The command line stores the
\* source (S) and then the accepted artifact, a compiled form (C) under the next
\* number (N), as two writes. A compiled form can also be stored alone, without a
\* number (D). The server stores everything that a run needs in one
\* batch: source, number, compiled form, inputs (I), header (H), the entries of
\* the two indexes (W, X) and, unless the policy is relaxed, the four rows of the
\* admission (A). A strict batch is synced. A power loss takes the last batch that
\* was not. TLC follows one shortest path into every state.
Batches == 2
VARIABLES file, synced, promised, path, reply
vars == <<file, synced, promised, path, reply>>

Init == file = <<>> /\ synced = 0 /\ promised = 0 /\ path = <<>> /\ reply = "-"

RECURSIVE Text(_)
Text(ops) == IF Len(ops) = 1 THEN Head(ops) ELSE Head(ops) \o "," \o Text(Tail(ops))
Has(f, item) == Cardinality({i \in DOMAIN f : item \in f[i]})
Bit(f, item) == IF Has(f, item) > 0 THEN item ELSE "-"
Step(op) == /\ path' = Append(path, op)
            /\ PrintT("VBROW:" \o Text(path') \o "|" \o reply' \o "|" \o Bit(file', "S") \o "|"
                      \o ToString(Has(file', "N")) \o ToString(Has(file', "C")) \o Bit(file', "D") \o "|" \o Bit(file', "I")
                      \o Bit(file', "H") \o Bit(file', "W") \o Bit(file', "X") \o Bit(file', "A")
                      \o "|" \o ToString(Len(file') - synced'))
Keep(why) == reply' = why /\ UNCHANGED <<file, synced, promised>>
Write(op, batch, strict) ==
    /\ Len(file) < Batches /\ file' = Append(file, batch) /\ reply' = "Ok"
    /\ synced' = (IF strict THEN Len(file') ELSE synced)
    /\ promised' = (IF strict THEN Len(file') ELSE promised)
    /\ Step(op)

Run(policy) == {"S", "N", "C", "I", "H", "W", "X"} \cup (IF policy = "relaxed" THEN {} ELSE {"A"})
Submit(op, policy) == IF Has(file, "H") > 0 THEN Keep("Exists") /\ Step(op)
                      ELSE Write(op, Run(policy), policy = "strict")
Refuse(op, enabled) == enabled /\ Keep("Failed") /\ Step(op)
Lose == /\ Len(file) > synced /\ file' = SubSeq(file, 1, Len(file) - 1) /\ reply' = "-"
        /\ UNCHANGED <<synced, promised>> /\ Step("lose1")
Next == \/ Write("source", {"S"}, FALSE) \/ Write("artifact", {"N", "C"}, TRUE)
        \/ Write("compiled", {"D"}, FALSE)
        \/ Write("artifact-plain", {"N", "C"}, FALSE)
        \/ Submit("run-relaxed", "relaxed") \/ Submit("run-plain", "plain") \/ Submit("run-strict", "strict")
        \/ Submit("run-owned", "strict")
        \/ Refuse("refuse-artifact", TRUE) \/ Refuse("unsynced-artifact", TRUE)
        \/ Refuse("refuse-run", Has(file, "H") = 0)
        \/ Lose
Spec == Init /\ [][Next]_vars
Seen == <<file, synced, promised>>

TypeOK == Len(file) <= Batches /\ synced \in 0..Len(file)
\* A run that has a header has everything that its recovery reads, and no part of
\* a run is there without its header.
RunIsWhole == /\ (Has(file, "H") > 0 => \A item \in {"S", "C", "I", "W", "X"} : Has(file, item) > 0)
              /\ (Has(file, "H") = 0 => \A item \in {"I", "W", "X", "A"} : Has(file, item) = 0)
\* The counter stands at the number of artifacts that were numbered.
EveryNumberHasItsArtifact == Has(file, "N") = Has(file, "C")
OneSubmission == Has(file, "H") <= 1
\* A promise is made only behind the sync that covers it. The replay asks production
\* after every step how many batches are not synced.
PromisesAreSynced == promised <= synced
PromisesSurvive == promised <= Len(file)
====
