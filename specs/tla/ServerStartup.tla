---- MODULE ServerStartup ----
(* The whole server across starts and crashes. One store holds the runs; the engine has
   Places. A start settles the stored runs in order of their id and then serves. The server
   may die at any moment, also between two runs of a start, and is started again.
   What the store holds of a run:
     "L" sound and unfinished,   "E" the same, but its lifetime ended while no server ran,
     "B" more rows than a start reads,   "D" a row that does not decode,   "O" over.
   What the server does with it: "a" active, "w" waits for a place, "s" set aside by name. *)
EXTENDS Naturals, FiniteSets, Sequences, TLC

CONSTANTS Count, Places, MaxStarts

Runs == 1..Count
Kinds == {"L", "E", "B", "D", "O"}

VARIABLES store, first, held, phase, next, starts, endings
vars == <<store, first, held, phase, next, starts, endings>>

Init ==
    /\ store \in [Runs -> Kinds] /\ first = store
    /\ held = [r \in Runs |-> "-"]
    /\ phase = "Down" /\ next = 1 /\ starts = 0
    /\ endings = [r \in Runs |-> 0]

Active == {r \in Runs : held[r] = "a"}

Text(f) == LET F[i \in 0..Count] == IF i = 0 THEN "" ELSE F[i - 1] \o f[i] IN F[Count]

(* What the store held at the start of this start. A start writes only the endings of runs
   whose lifetime is over. *)
Before == [r \in Runs |-> IF r < next /\ endings[r] = starts THEN "E" ELSE store[r]]
Row(done) == PrintT("VBROW:" \o Text(Before) \o "|" \o done \o "|" \o Text(store) \o "|" \o Text(held))

Start ==
    /\ phase = "Down" /\ starts < MaxStarts
    /\ phase' = "Starting" /\ next' = 1 /\ starts' = starts + 1
    /\ held' = [r \in Runs |-> "-"]
    /\ UNCHANGED <<store, first, endings>>

(* Production: ipc_serve/startup.rs `recover_found` and `recover_one`. *)
Settle ==
    /\ phase = "Starting" /\ next <= Count
    /\ next' = next + 1
    /\ held' = [held EXCEPT ![next] =
         CASE store[next] = "L" /\ Cardinality(Active) < Places -> "a"
           [] store[next] \in {"L", "E"} /\ Cardinality(Active) >= Places -> "w"
           [] store[next] \in {"B", "D"} -> "s"
           [] OTHER -> "-"]
    /\ IF store[next] = "E" /\ Cardinality(Active) < Places
       THEN /\ store' = [store EXCEPT ![next] = "O"]
            /\ endings' = [endings EXCEPT ![next] = IF @ = 0 THEN starts ELSE 99]
       ELSE UNCHANGED <<store, endings>>
    /\ UNCHANGED <<first, phase, starts>>

Serve ==
    /\ phase = "Starting" /\ next > Count
    /\ Row("-")
    /\ phase' = "Serving"
    /\ UNCHANGED <<store, first, held, next, starts, endings>>

(* A run that does not stop by itself fills its history. The server fails it before the
   history is longer than a start reads. *)
AtTheLimit(r) == "O"

End(r) ==
    /\ phase = "Serving" /\ held[r] = "a"
    /\ store' = [store EXCEPT ![r] = AtTheLimit(r)]
    /\ held' = [held EXCEPT ![r] = "-"]
    /\ UNCHANGED <<first, phase, next, starts, endings>>

GetPlace(r) ==
    /\ phase = "Serving" /\ held[r] = "w" /\ Cardinality(Active) < Places
    /\ IF store[r] = "E"
       THEN /\ held' = [held EXCEPT ![r] = "-"] /\ store' = [store EXCEPT ![r] = "O"]
            /\ endings' = [endings EXCEPT ![r] = IF @ = 0 THEN starts ELSE 99]
       ELSE held' = [held EXCEPT ![r] = "a"] /\ UNCHANGED <<store, endings>>
    /\ UNCHANGED <<first, phase, next, starts>>

Crash ==
    /\ phase # "Down" /\ starts < MaxStarts
    /\ phase = "Starting" => Row(ToString(next - 1))
    /\ phase' = "Down" /\ held' = [r \in Runs |-> "-"]
    /\ UNCHANGED <<store, first, next, starts, endings>>

Work == Start \/ Settle \/ Serve \/ \E r \in Runs : End(r) \/ GetPlace(r)
Next == Work \/ Crash
Spec == Init /\ [][Next]_vars /\ WF_vars(Start) /\ WF_vars(Settle) /\ WF_vars(Serve)
             /\ \A r \in Runs : WF_vars(End(r)) /\ WF_vars(GetPlace(r))

TypeOK ==
    /\ store \in [Runs -> Kinds] /\ held \in [Runs -> {"-", "a", "w", "s"}]
    /\ phase \in {"Down", "Starting", "Serving"} /\ next \in 1..(Count + 1)
    /\ starts \in 0..MaxStarts /\ Cardinality(Active) <= Places

(* Whatever crashed, a server that serves has every unfinished run in its hands. *)
SoundRunsAreKept == phase = "Serving" =>
    \A r \in Runs : first[r] \in {"L", "E"} => store[r] = "O" \/ held[r] \in {"a", "w"}

(* A run that this server could once serve never becomes one that it cannot. *)
NoRunIsStranded == \A r \in Runs : store[r] \in {"B", "D"} => first[r] = store[r]

(* A run that cannot be served is named on every start, and nothing else is. *)
UnusableRunsAreNamed == phase = "Serving" =>
    {r \in Runs : held[r] = "s"} = {r \in Runs : first[r] \in {"B", "D"}}

(* A crash in the middle of a start never makes a run end twice. *)
OneEnding == \A r \in Runs : endings[r] <= MaxStarts

EverySoundRunEnds == \A r \in Runs : first[r] \in {"L", "E"} ~> store[r] = "O"
====
