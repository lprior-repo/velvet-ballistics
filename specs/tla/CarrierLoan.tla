--------------------------- MODULE CarrierLoan ---------------------------
EXTENDS Naturals, Sequences, TLC
VARIABLES phase, a, w, result, bytes, work, open, available
vars == <<phase, a, w, result, bytes, work, open, available>>

\* Record cap 128, account caps 898 and 1539. A loan reserves the outer
\* record first. Component charges commit allocation before checking work.
Init == /\ phase = "New" /\ bytes = 0 /\ work = 0 /\ open = TRUE /\ available = TRUE
        /\ result = "Pending" /\ a = 0 /\ w = 0
Loan == /\ phase = "New" /\ available /\ available' = FALSE /\ phase' = "Loaned"
        /\ bytes' = 896 /\ work' = 1536
        /\ UNCHANGED <<a,w,result,open>>
Settle == /\ phase = "Loaned" /\ available' = available /\ phase' = "Spent"
          /\ a' \in {0,1,2,3} /\ w' \in {0,2,3,4}
          /\ open' = (a' <= 2 /\ w' <= 3)
          /\ result' = CASE a' > 2 -> "Allocation"
                          [] a' <= 2 /\ w' > 3 -> "Work"
                          [] OTHER -> "Accepted"
          /\ bytes' = IF a' <= 2 THEN bytes + a' ELSE bytes
          /\ work' = IF open' THEN work + w' ELSE work
Abandon == /\ phase = "Loaned" /\ available' = available /\ phase' = "Spent"
           /\ open' = FALSE /\ result' = "Dropped"
           /\ UNCHANGED <<a,w,bytes,work>>
Probe == /\ phase = "Spent" /\ phase' = "Done"
         /\ PrintT("VBROW:Loan|" \o ToString(a) \o "|" \o ToString(w) \o "|" \o result
                   \o "|" \o ToString(bytes) \o "|" \o ToString(work)
                   \o (IF open THEN "|Open" ELSE "|Closed") \o (IF available THEN "|Loan" ELSE "|NoLoan"))
         /\ UNCHANGED <<a,w,result,bytes,work,open,available>>
Next == Loan \/ Settle \/ Abandon \/ Probe \/ (phase = "Done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
SingleUse == (phase = "New") = available
Bounded == bytes <= 898 /\ work <= 1539
FailClosed == phase \in {"Spent", "Done"} => (open = (result = "Accepted"))
Progress == <>(phase = "Done")
=============================================================================
