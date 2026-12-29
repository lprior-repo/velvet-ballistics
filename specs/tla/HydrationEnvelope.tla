---- MODULE HydrationEnvelope ----
EXTENDS Naturals, Sequences, TLC
\* Start with one verified schedule holding a single lane. The two passes
\* share ticket and integrity guards. Only tail replay materializes a slot.
VARIABLES mode, input, label, op, verdict, live, value, taint
vars == <<mode, input, label, op, verdict, live, value, taint>>
Payloads == {"Null", "False", "Negative"}
Labels == {"Clean", "Secret", "Derived"}
First == {"Ready", "Run", "Key", "Bounds", "Fence", "Output", "Abi", "Length", "Digest", "Suffix", "Outside"}
Again == {"Repeat", "ChangedValue", "ChangedTaint"}
Init == /\ mode \in {"Tail", "Accounting"} /\ input \in Payloads /\ label \in Labels
        /\ op = "Scheduled" /\ live = 1 /\ value = "Unset" /\ taint = "Unset" /\ verdict = "Ok"
\* The event-only pass checks schedule identity (including ABI) before its
\* expected-ABI list. Tail checks the list before schedule identity.
Check(a) == CASE a \in {"Run", "Key", "Bounds", "Length", "Digest"} -> a
              [] a \in {"Output", "Fence"} -> "Mismatch"
              [] a = "Abi" -> IF mode = "Tail" THEN "Abi" ELSE "Mismatch"
              [] a = "Suffix" /\ mode = "Tail" -> "Decode"
              [] a = "Outside" /\ mode = "Tail" -> "Outside"
              [] OTHER -> "Ok"
Complete == /\ op = "Scheduled" /\ op' \in First /\ verdict' = Check(op')
            /\ live' = IF verdict' = "Ok" THEN 0 ELSE live
            /\ IF mode = "Tail" /\ verdict' = "Ok"
               THEN /\ value' = input /\ taint' = label
               ELSE UNCHANGED <<value, taint>>
Replay == /\ op = "Ready" /\ op' \in Again
          /\ verdict' = IF op' = "Repeat" THEN "Ok" ELSE "Conflict"
          /\ UNCHANGED <<live, value, taint>>
Advance == /\ UNCHANGED <<mode, input, label>> /\ (Complete \/ Replay)
           /\ PrintT("VBROW:" \o mode \o "|" \o input \o "|" \o label \o "|" \o op' \o "|"
                     \o verdict' \o "|" \o ToString(live') \o "|" \o value' \o "|" \o taint')
Next == Advance \/ (op \notin {"Scheduled", "Ready"} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ live \in 0..1 /\ value \in Payloads \cup {"Unset"} /\ taint \in Labels \cup {"Unset"}
          /\ op \in First \cup Again \cup {"Scheduled"}
Published == IF mode = "Tail" /\ op \in Again \cup {"Ready"}
             THEN <<value, taint>> = <<input, label>> ELSE <<value, taint>> = <<"Unset", "Unset">>
ReleasedOnce == live = (IF op \in Again \cup {"Ready"} \/ (mode = "Accounting" /\ op \in {"Suffix","Outside"}) THEN 0 ELSE 1)
Identity == /\ op \in {"Output", "Fence"} => verdict = "Mismatch"
            /\ op = "Abi" => verdict = (IF mode = "Accounting" THEN "Mismatch" ELSE "Abi")
Integrity == op \in {"Run", "Key", "Bounds", "Length", "Digest"} => verdict = op
Materialization == /\ op = "Suffix" => verdict = (IF mode = "Accounting" THEN "Ok" ELSE "Decode")
                   /\ op = "Outside" => verdict = (IF mode = "Accounting" THEN "Ok" ELSE "Outside")
ExactReplay == /\ op \in {"Ready", "Repeat"} => verdict = "Ok"
               /\ op \in {"ChangedValue", "ChangedTaint"} => verdict = "Conflict"
====
