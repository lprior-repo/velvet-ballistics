---- MODULE BlobCustody ----
EXTENDS Naturals, TLC, Sequences
\* Sequential doctor probe. No run references in this domain. The Rust replay
\* checks a second digest too. Presence is visibility, not crash durability.
VARIABLES present, before, op, result
Init == /\ present = 0 /\ before = 0 /\ op = "Init" /\ result = "Init"
Put == /\ op' \in {"Put", "Forged"}
       /\ result' = IF op' = "Forged" THEN "Mismatch" ELSE "Ok"
       /\ present' = IF result' = "Ok" THEN 1 ELSE present
Trim == /\ op' = "Trim"
        /\ result' = IF present = 0 THEN "Missing" ELSE "Ok"
        /\ present' = 0
ChangeBlob ==
    /\ before' = present
    /\ (Put \/ Trim)
    /\ PrintT("VBROW:" \o ToString(present) \o "|" \o op' \o "|" \o result'
              \o "|" \o ToString(present'))
Next == ChangeBlob
Stored == op = "Put" => (present = 1 /\ result = "Ok")
DigestGuard == op = "Forged" => (present = before /\ result = "Mismatch")
Removed == (op = "Trim" /\ before = 1) => (present = 0 /\ result = "Ok")
MissingRefused == (op = "Trim" /\ before = 0) => (present = 0 /\ result = "Missing")
====
