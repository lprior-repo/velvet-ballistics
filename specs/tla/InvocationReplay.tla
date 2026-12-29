---- MODULE InvocationReplay ----
EXTENDS Naturals, Sequences, TLC

\* Three independent families of replay prefixes. A repeat inside a repeat
\* makes four calls. The first starts behind two control steps; an inner
\* turn costs three and an outer turn goes through four more control steps.
VARIABLES lane, n, sequence, fault, accepted, completed, reported
vars == <<lane, n, sequence, fault, accepted, completed, reported>>
Init == /\ lane \in {"legacy", "nested", "run", "action"}
        /\ n = 0 /\ sequence = 0 /\ fault = "valid"
        /\ accepted = TRUE /\ completed = FALSE /\ reported = 0
Result(ok) == IF ok THEN "ok" ELSE "blocked"
Legacy ==
    /\ lane = "legacy" /\ n < 3 /\ n' = n + 1
    /\ accepted' = ~completed
    /\ completed' = (completed \/ n = 1)
    /\ UNCHANGED <<lane, sequence, fault, reported>>
    /\ PrintT("VBROW:legacy|" \o ToString(n') \o "|" \o Result(accepted')
              \o (IF completed' THEN "|done" ELSE "|open"))

\* Already completed calls may only be reissued with all three witnesses.
Reissue(adjacent, crossed, later) == adjacent /\ crossed /\ later
Nested ==
    /\ lane = "nested" /\ n < 4 /\ accepted /\ n' = n + 1
    /\ fault' \in IF n = 0 THEN {"valid"} ELSE {"valid","start","edge","sequence"}
    /\ sequence' = IF n = 0 THEN 2 ELSE sequence + (IF n = 2 THEN 7 ELSE 3)
    /\ accepted' = (~completed \/ Reissue(fault' # "start", fault' # "edge", fault' # "sequence"))
    /\ completed' = TRUE
    /\ UNCHANGED <<lane, reported>>
    /\ PrintT("VBROW:nested|" \o ToString(n') \o "|" \o ToString(sequence')
              \o "|" \o fault' \o "|" \o Result(accepted'))

\* Old (epoch=1, try=1) vs the next run at try one or the same run at try two.
Late ==
    /\ lane \in {"run","action"} /\ n = 0 /\ n' = 1
    /\ LET epoch == IF lane = "run" THEN 2 ELSE 1
           attempt == IF lane = "run" THEN 1 ELSE 2
       IN /\ accepted' = (epoch = 1 /\ attempt = 1)
          /\ reported' = IF epoch > 1 THEN epoch ELSE attempt
          /\ PrintT("VBROW:late|" \o lane \o "|" \o ToString(epoch) \o "|"
                    \o ToString(attempt) \o "|1|" \o ToString(reported'))
    /\ UNCHANGED <<lane, sequence, fault, completed>>
Next == Legacy \/ Nested \/ Late \/ UNCHANGED vars
OldCompletion == lane = "legacy" => (completed = (n >= 2) /\ accepted = (n < 3))
LoopAuthority == lane = "nested" /\ n > 0 =>
    (accepted = (fault = "valid") /\ sequence = <<2,5,12,15>>[n])
StaleReason == lane \in {"run","action"} /\ n > 0 => (~accepted /\ reported = 2)
====
