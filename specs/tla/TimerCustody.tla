---- MODULE TimerCustody ----
EXTENDS Naturals, Sequences, TLC
VARIABLES schedule, pc, home, dest, timers, done, cancelled
vars == <<schedule,pc,home,dest,timers,done,cancelled>>
Schedules == {
    <<"Move","Start","Stale","Fire","RefuseMove","Due","Stale">>,
    <<"Move","Start","Cancel","FullFire","RefuseMove","Due","Stale">>,
    <<"Peer","FullMove","Start","Move","Start","Due","Due","Stale">>,
    <<"Move","Start","Fire","Early","Due","Stale">>}
Init == /\ schedule \in Schedules /\ pc = 1 /\ home = 1 /\ dest = "-"
        /\ timers = {} /\ done = {} /\ cancelled = {}
Bit(p) == IF p THEN "1" ELSE "0"
Emit(result, journal) ==
    /\ pc' = pc + 1 /\ UNCHANGED schedule
    /\ PrintT("VBROW:" \o schedule[3] \o "|" \o ToString(pc)
        \o "|" \o schedule[pc] \o "|" \o result \o "|" \o ToString(home') \o Bit(dest' # "-")
        \o "|" \o Bit(1 \in timers') \o Bit(2 \in timers') \o "|" \o Bit(1 \in done') \o Bit(2 \in done')
        \o Bit(2 \in cancelled') \o "|" \o journal)
Reject(result) == UNCHANGED <<home,dest,timers,done,cancelled>> /\ Emit(result,"-")
Generation(run) == IF run \in timers THEN "Destination" ELSE "Absent"
Deliver(token) == IF token # Generation(2) THEN Reject("Invalid")
                  ELSE IF dest # "-" THEN Reject("Full")
                  ELSE /\ dest' = "F" /\ UNCHANGED <<home,timers,done,cancelled>> /\ Emit("Ok","-")
Enqueue(command) == /\ dest = "-" /\ dest' = command /\ UNCHANGED <<home,timers,done,cancelled>>
                    /\ Emit("Ok","-")
Start == /\ dest \in {"1","2"} /\ dest' = "-" /\ UNCHANGED <<home,done,cancelled>>
         /\ timers' = timers \cup {IF dest = "1" THEN 1 ELSE 2}
         /\ Emit("Ok",dest \o "ADO0WP1U")
Due == /\ timers # {} /\ dest' = "-" /\ UNCHANGED home
       /\ LET run == IF 1 \in timers THEN 1 ELSE 2 IN
          /\ timers' = timers \ {run}
          /\ IF dest = "C" THEN /\ cancelled' = {run} /\ UNCHANGED done /\ Emit("Ok","2C")
                            ELSE /\ done' = done \cup {run} /\ UNCHANGED cancelled
                                 /\ Emit("Ok",ToString(run) \o "R2PF")
Service == /\ pc \in DOMAIN schedule
           /\ CASE schedule[pc] = "Move" -> /\ home = 1 /\ dest = "-" /\ home' = 0 /\ dest' = "2"
                                             /\ UNCHANGED <<timers,done,cancelled>> /\ Emit("Moved","-")
                [] schedule[pc] = "FullMove" -> dest # "-" /\ Reject("Full")
                [] schedule[pc] = "Peer" -> Enqueue("1")
                [] schedule[pc] = "Start" -> Start
                [] schedule[pc] \in {"Fire","FullFire"} -> Deliver("Destination")
                [] schedule[pc] = "Cancel" -> 2 \in timers /\ Enqueue("C")
                [] schedule[pc] = "Stale" -> Deliver(IF pc = 3 THEN "Home" ELSE "Destination")
                [] schedule[pc] = "RefuseMove" -> dest \in {"C","F"} /\ Reject("Owned")
                [] schedule[pc] = "Early" -> /\ dest = "F" /\ dest' = "-"
                                             /\ UNCHANGED <<home,timers,done,cancelled>> /\ Emit("Invalid","-")
                [] schedule[pc] = "Due" -> Due
Next == Service \/ (pc > Len(schedule) /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
TypeOK == /\ pc \in 1..(Len(schedule)+1) /\ home \in 0..1 /\ dest \in {"-","1","2","F","C"}
          /\ timers \subseteq {1,2} /\ done \subseteq {1,2} /\ cancelled \subseteq {2}
Custody == /\ timers \cap (done \cup cancelled) = {} /\ done \cap cancelled = {}
           /\ (dest \in {"F","C"} => 2 \in timers)
           /\ (pc > Len(schedule) => /\ home = 0 /\ dest = "-" /\ timers = {}
                                     /\ (2 \in cancelled <=> schedule[3] = "Cancel")
                                     /\ (2 \in done <=> schedule[3] # "Cancel")
                                     /\ (1 \in done <=> schedule[1] = "Peer"))
FiniteProgress == <>(pc > Len(schedule))
====
