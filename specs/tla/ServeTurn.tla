--------------------------- MODULE ServeTurn ---------------------------
EXTENDS Naturals, TLC, Sequences
\* After StartupIsolation.Serve, idle socket and one queued inspect.
\* Two batches (64 + 1). Safety at return only, terminal stutter, no fairness.
VARIABLES fault, result, committed, pending, commands
vars == <<fault, result, committed, pending, commands>>
Init == /\ fault \in {"first", "last", "none"} /\ result = "ready"
        /\ committed = 0 /\ pending = 65 /\ commands = 1
ServeTurn == /\ result = "ready" /\ UNCHANGED fault
             /\ result' = IF fault = "none" THEN "alive" ELSE "duplicate"
             /\ committed' = CASE fault = "first" -> 0 [] fault = "last" -> 64 [] OTHER -> 65
             /\ pending' = 65 - committed'
             /\ commands' = IF fault = "first" THEN 1 ELSE 0
             /\ PrintT("VBROW:" \o fault \o "|" \o result' \o "|" \o ToString(committed')
                       \o "|" \o ToString(pending') \o "|" \o ToString(commands'))
Next == ServeTurn \/ (result # "ready" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ fault \in {"first", "last", "none"} /\ commands \in 0..1
          /\ result \in {"ready", "duplicate", "alive"}
          /\ committed \in 0..65 /\ pending \in 0..65
FlushBoundary == result # "ready" =>
    /\ committed + pending = 65
    /\ (result = "alive") = (fault = "none")
    /\ pending = CASE fault = "first" -> 65 [] fault = "last" -> 1 [] OTHER -> 0
TickBetweenFlushes == result # "ready" => (commands = 1) = (fault = "first")
====
