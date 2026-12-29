---- MODULE FencingRestore ----
EXTENDS Naturals, TLC, Sequences
CONSTANT Rewind
VARIABLES restart, peer, abort, phase, high, current, tickets, cost, key, candidate
inputs == <<restart, peer, abort>>
ledger == <<high, current, tickets, cost>>
vars == <<inputs, phase, ledger, key, candidate>>
Floor == IF peer THEN 9 ELSE 1
Init == /\ restart \in BOOLEAN /\ peer \in BOOLEAN /\ abort \in BOOLEAN
        /\ phase = "issue" /\ high = 0 /\ current = 0 /\ tickets = 0 /\ cost = 0 /\ key = 99 /\ candidate = 0
CountIssue == /\ phase = "issue" /\ phase' = "load"
              /\ high' = 1 /\ current' = 1 /\ tickets' = 1 /\ cost' = 1 /\ UNCHANGED <<key,candidate>>
Load == /\ phase = "load" /\ phase' = IF restart THEN "restore" ELSE "failed"
        /\ high' = IF peer THEN 9 ELSE IF restart THEN 0 ELSE high
        /\ current' = IF restart THEN 0 ELSE current
        /\ tickets' = IF restart THEN 0 ELSE tickets
        /\ cost' = IF restart THEN 0 ELSE cost
        /\ UNCHANGED <<key,candidate>>
RestoreIssued == /\ phase = "restore" /\ phase' = "failed"
                 /\ high' = (IF high > 1 THEN high ELSE 1) /\ current' = 1 /\ tickets' = 1 /\ cost' = 1
                 /\ UNCHANGED <<key,candidate>>
RememberFailed == /\ phase = "failed" /\ phase' = "prepare" /\ key' = 41
                  /\ high' = IF Rewind THEN 0 ELSE high
                  /\ UNCHANGED <<current,tickets,cost,candidate>>
Prepare == /\ phase = "prepare" /\ phase' = IF abort THEN "reject" ELSE "publish"
           /\ candidate' = high + 1 /\ UNCHANGED <<ledger,key>>
Reject == /\ phase = "reject" /\ phase' = "publish"
          /\ candidate' = high + 1 /\ UNCHANGED <<ledger,key>>
Publish == /\ phase = "publish" /\ phase' = "done"
           /\ high' = candidate /\ current' = candidate /\ tickets' = tickets /\ cost' = cost+1
           /\ UNCHANGED <<candidate,key>>
Next == /\ UNCHANGED inputs
        /\ (CountIssue \/ Load \/ RestoreIssued \/ RememberFailed \/ Prepare \/ Reject
            \/ Publish \/ (phase = "done" /\ UNCHANGED vars))
NoReuse == phase = "done" => current > Floor
Unpublished == phase \in {"prepare","reject","publish"} => current = 1
Retry == phase = "done" => <<tickets,cost,key>> = <<1,2,41>>
Bit(b) == IF b THEN "1" ELSE "0"
Rows == phase = "done" => PrintT("VBROW:" \o Bit(restart) \o Bit(peer) \o Bit(abort)
        \o "|" \o ToString(current) \o "|" \o ToString(key)
        \o "|" \o ToString(tickets) \o "|" \o ToString(cost))
====
