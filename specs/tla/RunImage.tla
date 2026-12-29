---- MODULE RunImage ----
EXTENDS Naturals, Sequences, TLC
\* One budgeted wait run, through its first two completed writes. The digest
\* is abstracted as the ordered sequence it binds, not as cryptographic bits.
Rows == <<"accept", "admit", "compat", "origin", "start", "write", "end",
          "start", "write", "end">>
VARIABLES path, n, admitted, origin, bound, sealed, result
vars == <<path, n, admitted, origin, bound, sealed, result>>
Init == /\ path = "" /\ n = 0 /\ admitted = FALSE /\ origin = FALSE
        /\ bound = <<>> /\ sealed = FALSE /\ result = ""
Emit(op, value) == /\ path' = IF n = 0 THEN op ELSE path \o "," \o op
                   /\ PrintT("VBROW:" \o path' \o "|" \o value)
Push == /\ ~sealed /\ n < Len(Rows)
        /\ n' = n + 1
        /\ admitted' = (admitted \/ Rows[n'] = "admit")
        /\ origin' = (origin \/ Rows[n'] = "origin")
        /\ bound' = Append(bound, n')
        /\ Emit("Push", ToString(n') \o ":" \o ToString(admitted') \o ":" \o ToString(origin'))
        /\ UNCHANGED <<sealed, result>>
Store == /\ ~sealed /\ n > 0 /\ Rows[n] = "end"
         /\ sealed' = TRUE /\ Emit("Store", ToString(Len(bound)))
         /\ UNCHANGED <<n, admitted, origin, bound, result>>
Load == /\ sealed /\ result = ""
        /\ \E op \in {"Whole", "Torn", "Flip", "Trailing", "Empty"} :
             /\ result' = CASE op = "Whole" -> "Loaded"
                           [] op = "Torn" -> "Length"
                           [] op = "Flip" -> "Digest"
                           [] OTHER -> "Body"
             /\ Emit(op, result')
        /\ UNCHANGED <<n, admitted, origin, bound, sealed>>
Next == Push \/ Store \/ Load \/ (result # "" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
HeadExact == admitted = (n >= 2) /\ origin = (n >= 4)
PrefixExact == bound = [i \in 1..n |-> i]
Refusal == result = "Loaded" => SubSeq(path, Len(path) - 4, Len(path)) = "Whole"
====
