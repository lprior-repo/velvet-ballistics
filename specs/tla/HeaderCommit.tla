---- MODULE HeaderCommit ----
EXTENDS Naturals, TLC, Sequences
\* One run, two versions. The strict batch publishes only after key validation.
VARIABLES row, before, request, result
Init == /\ row = 0 /\ before = 0 /\ request = 0 /\ result = "Init"
CommitRunHeader ==
    /\ before' = row
    /\ request' \in 0..2
    /\ result' = IF request' = 0 THEN "Invalid" ELSE "Ok"
    /\ row' = IF result' = "Ok" THEN request' ELSE row
    /\ PrintT("VBROW:" \o ToString(row) \o "|" \o ToString(request')
              \o "|" \o result' \o "|" \o ToString(row'))
Next == CommitRunHeader
Published == request # 0 => (result = "Ok" /\ row = request)
RefusalAtomic == (request = 0 /\ result # "Init") => (result = "Invalid" /\ row = before)
====
