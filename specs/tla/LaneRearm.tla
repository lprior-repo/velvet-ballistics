---- MODULE LaneRearm ----
\* A concurrent for_each lane that runs its items one after another through the same steps.
\* Steps 1 to 3 may fail. Step 1 names step 2 or step 3 as its handler, step 2 names step 3,
\* step 3 names none. Step 4 is the lane end. Every finished step is journaled before the
\* next one starts. A crash throws the frame away and Replay rebuilds it from the journal.
\* When step 4 sends the run back to step 1 the lane is re-armed: a succeeded step, and a
\* failed step whose chain of handlers ends in success inside the lane, become Pending. The
\* live driver and the replay use the same function for it, LiveRearm and ReplayRearm.
EXTENDS Naturals, Sequences, TLC

CONSTANT Items

VARIABLES count, first, cur, pc, st, journal, lost, unhandled

vars == <<count, first, cur, pc, st, journal, lost, unhandled>>

Steps == 1..4
Work == 1..3
Codes == {"P", "S", "F"}
Fresh == [s \in Steps |-> "P"]
NoHandler == 0
Done == 5

Handler(h, s) == CASE s = 1 -> h [] s = 2 -> 3 [] OTHER -> NoHandler

RECURSIVE Recovered(_, _, _)
Recovered(h, states, s) ==
    LET next == Handler(h, s)
    IN  /\ next # NoHandler
        /\ \/ states[next] = "S"
           \/ states[next] = "F" /\ Recovered(h, states, next)

Refused(h, states) == \E s \in Steps: states[s] = "F" /\ ~Recovered(h, states, s)

WriteAt(states, i) == IF i \in DOMAIN states THEN [states EXCEPT ![i] = "P"] ELSE states

\* The body keeps its success: it is re-armed when the next item enters it.
Rearm(h, states) == [s \in Steps |->
    IF states[s] = "F" \/ (states[s] = "S" /\ s # 1) THEN WriteAt(states, s)[s] ELSE states[s]]

LiveRearm(h, states) == Rearm(h, states)
ReplayRearm(h, states) == Rearm(h, states)

CanStart(states, s) == states[s] = "P" \/ (s = 1 /\ states[s] = "S")

Next1(h, s, result) == IF result = "F" THEN Handler(h, s) ELSE s + 1

\* Replay: the frame after the first n rows, or ok = FALSE where the frame refuses one.
RECURSIVE Replay(_, _, _, _)
Replay(h, total, rows, frame) ==
    IF rows = <<>> \/ ~frame.ok THEN frame
    ELSE LET row == Head(rows)
             s == row[1]
             marked == [frame.st EXCEPT ![s] = row[2]]
             wraps == s = 4 /\ frame.cur < total
         IN Replay(h, total, Tail(rows),
              IF ~CanStart(frame.st, s) \/ (wraps /\ Refused(h, marked))
              THEN [frame EXCEPT !.ok = FALSE]
              ELSE [ok |-> TRUE,
                    st |-> IF wraps THEN ReplayRearm(h, marked) ELSE marked,
                    cur |-> IF wraps THEN frame.cur + 1 ELSE frame.cur,
                    pc |-> IF wraps THEN 1
                           ELSE IF s = 4 THEN Done ELSE Next1(h, s, row[2])])

Rebuilt == Replay(first, count, journal, [ok |-> TRUE, st |-> Fresh, cur |-> 1, pc |-> 1])

Init == /\ count \in 1..Items
        /\ first \in {2, 3}
        /\ cur = 1
        /\ pc = 1
        /\ st = Fresh
        /\ journal = <<>>
        /\ lost = FALSE
        /\ unhandled = FALSE

Running == pc \in Steps /\ ~lost

\* A step that cannot start ends the run.
Stuck == /\ Running
         /\ ~CanStart(st, pc)
         /\ lost' = TRUE
         /\ UNCHANGED <<count, first, cur, pc, st, journal, unhandled>>

Work1(result) ==
    /\ Running
    /\ pc \in Work
    /\ CanStart(st, pc)
    /\ st' = [st EXCEPT ![pc] = result]
    /\ IF result = "F" /\ Handler(first, pc) = NoHandler
       THEN /\ lost' = TRUE
            /\ unhandled' = TRUE
            /\ UNCHANGED <<pc, journal>>
       ELSE /\ pc' = Next1(first, pc, result)
            /\ journal' = Append(journal, <<pc, result>>)
            /\ UNCHANGED <<lost, unhandled>>
    /\ UNCHANGED <<count, first, cur>>

LaneEnd ==
    /\ Running
    /\ pc = 4
    /\ CanStart(st, 4)
    /\ LET ended == [st EXCEPT ![4] = "S"]
       IN IF cur = count
          THEN /\ st' = ended
               /\ pc' = Done
               /\ UNCHANGED <<cur, lost>>
          ELSE IF Refused(first, ended)
               THEN /\ st' = ended
                    /\ lost' = TRUE
                    /\ UNCHANGED <<cur, pc>>
               ELSE /\ st' = LiveRearm(first, ended)
                    /\ cur' = cur + 1
                    /\ pc' = 1
                    /\ UNCHANGED lost
    /\ journal' = Append(journal, <<4, "S">>)
    /\ UNCHANGED <<count, first, unhandled>>

Crash ==
    /\ Running
    /\ LET frame == Rebuilt
       IN IF frame.ok
          THEN /\ st' = frame.st
               /\ cur' = frame.cur
               /\ pc' = frame.pc
               /\ UNCHANGED lost
          ELSE /\ lost' = TRUE
               /\ UNCHANGED <<cur, pc, st>>
    /\ UNCHANGED <<count, first, journal, unhandled>>

Over == ~Running /\ UNCHANGED vars

Advance == Stuck \/ (\E result \in {"S", "F"}: Work1(result)) \/ LaneEnd

Next == Advance \/ Crash \/ Over

Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)

TypeOK == /\ count \in 1..Items
          /\ first \in {2, 3}
          /\ cur \in 1..count
          /\ pc \in Steps \cup {Done}
          /\ st \in [Steps -> Codes]
          /\ Len(journal) <= 4 * Items
          /\ lost \in BOOLEAN
          /\ unhandled \in BOOLEAN

\* Only a failure that names no handler may end a run, with or without a crash.
OnlyUnhandledFailuresEndTheRun == lost => unhandled

\* The lane that takes its next item remembers no failure of the item before it.
NextItemStartsClean == (pc = 1 /\ cur > 1) => \A s \in Steps: st[s] # "F"

\* A run that is not lost passes every item through the lane end exactly once.
EveryItemEnds == pc = Done =>
    Len(SelectSeq(journal, LAMBDA row: row[1] = 4)) = count

Progress == <>(~Running)

\* Replay rows: what the lane end does to every combination of step states.
Word(states) == states[1] \o states[2] \o states[3] \o states[4]
Row(h, states) == PrintT("VBROW:" \o ToString(h) \o "|" \o Word(states) \o "|"
    \o (IF Refused(h, states) THEN "refused" ELSE Word(Rearm(h, states))))

ASSUME \A h \in {2, 3}: \A a, b, c \in Codes: Row(h, <<a, b, c, "S">>)

\* Probe the same LaneEnd transition on frame snapshots, including states that
\* normal journal generation never reaches. Step 2's handler is step 3.
FrameCodes == Codes \cup {"R", "W", "A", "K", "C"}
Decision(code, handled) ==
    IF code = "F" /\ ~handled THEN "refuse"
    ELSE IF code \in {"S", "F"} THEN "pending" ELSE "keep"

Edge(p, e, before) ==
    LET active == p = 1 /\ e = 4
        refused == active /\ Refused(2, before)
        result == IF e > 6 THEN "invalid" ELSE IF refused THEN "refuse" ELSE "ok"
        after == IF active /\ ~refused THEN LiveRearm(2, before) ELSE before
        decision == Decision(before[2], before[3] = "S")
    IN /\ (decision = "refuse") = Refused(2, before)
       /\ (result = "refuse") = (p = 1 /\ e = 4 /\ decision = "refuse")
       /\ (result = "invalid") = (e = 7)
       /\ IF p # 1 \/ e # 4 \/ decision = "refuse"
          THEN after = before
          ELSE after = <<"S", IF decision = "keep" THEN before[2] ELSE "P", "P", "P">>
       /\ PrintT("VBEDGE:" \o ToString(p) \o "|" \o ToString(e) \o "|" \o Word(before)
                 \o "|" \o decision \o "|" \o result \o "|" \o Word(after))

ASSUME /\ \A code \in FrameCodes, handler \in {"P", "S"}: Edge(1, 4, <<"S", code, handler, "S">>)
       /\ Edge(5, 4, <<"S", "F", "P", "S">>)
       /\ Edge(1, 3, <<"S", "S", "S", "S">>)
       /\ Edge(1, 7, <<"S", "S", "S", "S">>)

\* RunFrame::rearm indexes a zero-based slice. Try one past its end, then
\* the last valid index. The rejected write must preserve both cells.
ASSUME LET initial == [i \in 0..1 |-> IF i = 0 THEN "S" ELSE "F"]
           rejected == WriteAt(initial, 2)
           accepted == WriteAt(rejected, 1)
       IN /\ rejected = initial /\ accepted[0] = "S" /\ accepted[1] = "P"
          /\ PrintT("VBWRITE:2|" \o rejected[1])
          /\ PrintT("VBWRITE:1|" \o accepted[1])

====
