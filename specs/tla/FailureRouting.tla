---- MODULE FailureRouting ----
\* One step of any kind that can fail by itself, and what a restart makes of its failure.
\* Step 1 has the kind under test and may name step 3 as its handler. Step 2 follows step 1
\* and step 3. The engine journals a step when it ends. An unhandled failure ends the run.
\* A crash throws the frame away, and Replay rebuilds it by running the same steps again.
\* A concurrent for_each is not listed: plan validation refuses a handler outside its lanes.
EXTENDS Naturals, Sequences, TLC

Kinds == {"EvalExpr", "Choose", "BuildList", "BuildObject",
          "ForEachStart", "ForEachNext",
          "CollectStart", "CollectNext", "ReduceStart", "ReduceNext",
          "TogetherStart", "TogetherBranch", "TogetherJoin",
          "Ask", "WaitUntil", "WaitEvent"}

VARIABLES kind, handled, fails, pc, st, executed, journal, ended

vars == <<kind, handled, fails, pc, st, executed, journal, ended>>

Steps == 1..3
Fresh == [s \in Steps |-> "P"]
Done == 4

Fails(s) == s = 1 /\ fails
HasHandler(s) == s = 1 /\ handled

\* The kinds whose failure the engine and the replay send to the handler of the node.
LiveRoutes == Kinds
ReplayRoutes == Kinds

After(s) == CASE s = 1 -> 2 [] s = 2 -> Done [] OTHER -> 2

\* Where one step leads: the next step, or 0 when the run cannot go on.
Target(routes, s) ==
    IF ~Fails(s) THEN After(s)
    ELSE IF HasHandler(s) /\ (s = 1 => kind \in routes) THEN 3 ELSE 0

Code(s) == IF Fails(s) THEN "F" ELSE "S"

RECURSIVE Replay(_, _)
Replay(rows, frame) ==
    IF rows = <<>> \/ frame.pc = 0 THEN frame
    ELSE LET row == Head(rows)
         IN Replay(Tail(rows),
              IF row[1] # frame.pc \/ row[2] # Code(frame.pc)
              THEN [frame EXCEPT !.pc = 0]
              ELSE [pc |-> Target(ReplayRoutes, frame.pc),
                    st |-> [frame.st EXCEPT ![frame.pc] = Code(frame.pc)],
                    executed |-> frame.executed + 1])

Rebuilt == Replay(journal, [pc |-> 1, st |-> Fresh, executed |-> 0])

Init == /\ kind \in Kinds
        /\ handled \in BOOLEAN
        /\ fails \in BOOLEAN
        /\ pc = 1
        /\ st = Fresh
        /\ executed = 0
        /\ journal = <<>>
        /\ ended = FALSE

Running == pc \in Steps /\ ~ended

Step ==
    /\ Running
    /\ LET next == Target(LiveRoutes, pc)
       IN IF next = 0
          THEN /\ ended' = TRUE
               /\ UNCHANGED <<pc, st, executed, journal>>
          ELSE /\ pc' = next
               /\ st' = [st EXCEPT ![pc] = Code(pc)]
               /\ executed' = executed + 1
               /\ journal' = Append(journal, <<pc, Code(pc)>>)
               /\ UNCHANGED ended
    /\ UNCHANGED <<kind, handled, fails>>

Crash ==
    /\ Running
    /\ LET frame == Rebuilt
       IN IF frame.pc = 0
          THEN /\ ended' = TRUE
               /\ UNCHANGED <<pc, st, executed>>
          ELSE /\ pc' = frame.pc
               /\ st' = frame.st
               /\ executed' = frame.executed
               /\ UNCHANGED ended
    /\ UNCHANGED <<kind, handled, fails, journal>>

Over == ~Running /\ UNCHANGED vars

Next == Step \/ Crash \/ Over

Spec == Init /\ [][Next]_vars /\ WF_vars(Step)

TypeOK == /\ kind \in Kinds
          /\ handled \in BOOLEAN
          /\ fails \in BOOLEAN
          /\ pc \in Steps \cup {Done}
          /\ st \in [Steps -> {"P", "S", "F"}]
          /\ executed \in 0..3
          /\ Len(journal) <= 3
          /\ ended \in BOOLEAN

\* A run ends early only because of a failure that names no handler.
OnlyUnhandledFailuresEndTheRun == ended => fails /\ ~handled

\* The run was charged once for every step its history shows, and it stands behind the last.
ChargedForItsHistory ==
    /\ executed = Len(journal)
    /\ \A s \in Steps: st[s] # "P" <=> \E i \in 1..Len(journal): journal[i][1] = s

\* A handled failure reaches its handler, a run without a failure never does.
HandlerRunsOnFailureOnly == pc = Done => (st[3] = "S" <=> fails)

Completes == (~fails \/ handled) ~> (pc = Done)

ASSUME \A k \in Kinds: \A h \in BOOLEAN:
    PrintT("VBROW:" \o k \o "|" \o (IF h THEN "handler" ELSE "none") \o "|"
        \o (IF h /\ k \in LiveRoutes THEN "routed" ELSE "ended"))

====
