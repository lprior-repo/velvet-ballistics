---- MODULE CommandDrain ----
EXTENDS Naturals, Sequences, TLC

(* One accepted cancel produces exactly one row. The writer holds one row.
   Drain returns without flushing the last row or releasing unrelated timers. *)
VARIABLES seed, commands, left, applied, written, pending
vars == <<seed, commands, left, applied, written, pending>>
Init == /\ seed \in 0..1 /\ commands \in 0..3
        /\ left = commands /\ applied = 0 /\ written = 0 /\ pending = seed

Serve == /\ left > 0
         /\ written' = written + pending /\ pending' = 1
         /\ left' = left - 1 /\ applied' = applied + 1
         /\ UNCHANGED <<seed, commands>>

Return == /\ left = 0 /\ UNCHANGED vars
          /\ PrintT("VBROW:" \o ToString(seed) \o "|" \o ToString(commands)
                    \o "|" \o ToString(written) \o "|" \o ToString(pending))
Spec == Init /\ [][Serve \/ Return]_vars /\ WF_vars(Serve)
Custody == /\ left + applied = commands
           /\ written + pending = seed + applied
           /\ pending = IF applied = 0 THEN seed ELSE 1
Drained == <>(left = 0)
====
