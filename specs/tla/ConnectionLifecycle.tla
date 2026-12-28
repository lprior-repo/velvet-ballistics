---- MODULE ConnectionLifecycle ----
EXTENDS Naturals, FiniteSets, Sequences, TLC

(* A table with fewer places than there are clients. A turn answers what the
   held clients asked, takes in the line, answers the ones it took in, and
   closes whoever is over the limit. Clients act between turns only.
   `age` is the server's clock of a connection: it starts when the connection
   is taken in, when a request was answered and when a frame begins.
   `span` and `cut` are observations no decision reads: how long the
   current frame has really been unfinished and who was displaced with a
   complete request unread. *)
CONSTANTS Peers, Table, Limit
VARIABLES place, age, partial, asked, phase, fresh, span, cut
vars == <<place, age, partial, asked, phase, fresh, span, cut>>

Held == {p \in Peers : place[p] = "Held"}
Line == {p \in Peers : place[p] = "Line"}

(* The three decisions of the server. *)
Room(held, new, places) ==
    IF held < places THEN "Free" ELSE IF new < held THEN "Displace" ELSE "Wait"
StartsClock(buffered) == buffered = 0
Overdue(p) == age[p] >= Limit

Init == /\ place = [p \in Peers |-> "Out"] /\ age = [p \in Peers |-> 0]
        /\ partial = [p \in Peers |-> FALSE] /\ asked = [p \in Peers |-> FALSE]
        /\ phase = "Wait" /\ fresh = {} /\ span = [p \in Peers |-> 0]
        /\ cut = {}

Dial(p) == /\ phase = "Wait" /\ place[p] = "Out" /\ place' = [place EXCEPT ![p] = "Line"]
           /\ asked' = [asked EXCEPT ![p] = FALSE]
           /\ UNCHANGED <<age, partial, phase, fresh, span, cut>>
(* A client writes a whole request, or completes the one it began. *)
Ask(p) == /\ phase = "Wait" /\ place[p] \in {"Line", "Held"} /\ ~asked[p]
          /\ asked' = [asked EXCEPT ![p] = TRUE]
          /\ PrintT("VBROW:Ask|" \o place[p] \o "|" \o ToString(asked'[p]))
          /\ UNCHANGED <<place, age, partial, phase, fresh, span, cut>>
(* The server reads one more byte of a frame that is not complete. *)
Dribble(p) == /\ phase = "Wait" /\ p \in Held /\ ~asked[p] /\ ~Overdue(p)
              /\ LET buffered == IF partial[p] THEN 1 ELSE 0 IN
                 /\ age' = [age EXCEPT ![p] = IF StartsClock(buffered) THEN 0 ELSE @]
                 /\ PrintT("VBROW:Byte|" \o ToString(buffered) \o "|" \o
                           (IF StartsClock(buffered) THEN "1" ELSE "0"))
              /\ partial' = [partial EXCEPT ![p] = TRUE]
              /\ span' = [span EXCEPT ![p] = IF partial[p] THEN @ ELSE 0]
              /\ UNCHANGED <<place, asked, phase, fresh, cut>>
(* The server never sleeps past a deadline. *)
Tick == /\ phase = "Wait" /\ (\E p \in Held : TRUE) /\ \A p \in Held : ~Overdue(p)
        /\ age' = [p \in Peers |-> IF p \in Held THEN age[p] + 1 ELSE 0]
        /\ span' = [p \in Peers |-> IF p \in Held /\ partial[p] /\ span[p] <= Limit
                                    THEN span[p] + 1 ELSE span[p]]
        /\ UNCHANGED <<place, partial, asked, phase, fresh, cut>>

Answer(who) == /\ asked' = [p \in Peers |-> asked[p] /\ p \notin who]
               /\ partial' = [p \in Peers |-> partial[p] /\ ~(p \in who /\ asked[p])]
               /\ span' = [p \in Peers |-> IF p \in who /\ asked[p] THEN 0 ELSE span[p]]
               /\ age' = [p \in Peers |-> IF p \in who /\ asked[p] THEN 0 ELSE age[p]]
Turn == /\ phase = "Wait" /\ phase' = "Accept" /\ fresh' = {} /\ Answer(Held)
        /\ UNCHANGED <<place, cut>>

Idlest(p) == /\ p \in Held \ fresh /\ \A q \in Held \ fresh : age[q] <= age[p]
Admit(p, out) ==
    /\ place' = [q \in Peers |-> IF q = p THEN "Held" ELSE IF q \in out THEN "Out" ELSE place[q]]
    /\ age' = [q \in Peers |-> IF q \in out \cup {p} THEN 0 ELSE age[q]]
    /\ span' = [q \in Peers |-> IF q \in out \cup {p} THEN 0 ELSE span[q]]
    /\ partial' = [q \in Peers |-> partial[q] /\ q \notin out \cup {p}]
    /\ asked' = [q \in Peers |-> asked[q] /\ q \notin out]
    /\ cut' = cut \cup {q \in out : asked[q]}
    /\ fresh' = fresh \cup {p} /\ UNCHANGED <<phase>>
Accept ==
    LET held == Cardinality(Held)
        new == Cardinality(fresh)
        room == Room(held, new, Table) IN
    /\ phase = "Accept"
    /\ PrintT("VBROW:Room|" \o ToString(held) \o "|" \o ToString(new) \o "|"
              \o ToString(Table) \o "|" \o room)
    /\ IF Line = {} \/ room = "Wait"
       THEN phase' = "Close" /\ UNCHANGED <<place, age, partial, asked, fresh, span, cut>>
       ELSE \E p \in Line : IF room = "Free" THEN Admit(p, {})
                            ELSE \E old \in Peers : Idlest(old) /\ Admit(p, {old})
Close == /\ phase = "Close" /\ phase' = "Answered" /\ Answer(fresh) /\ fresh' = {}
         /\ UNCHANGED <<place, cut>>
Expire == /\ phase = "Answered" /\ phase' = "Wait"
          /\ place' = [p \in Peers |-> IF p \in Held /\ Overdue(p) THEN "Out" ELSE place[p]]
          /\ partial' = [p \in Peers |-> partial[p] /\ ~(p \in Held /\ Overdue(p))]
          /\ span' = [p \in Peers |-> IF p \in Held /\ Overdue(p) THEN 0 ELSE span[p]]
          /\ age' = [p \in Peers |-> IF p \in Held /\ Overdue(p) THEN 0 ELSE age[p]]
          /\ asked' = [p \in Peers |-> asked[p] /\ ~(p \in Held /\ Overdue(p))]
          /\ UNCHANGED <<fresh, cut>>

Server == Turn \/ Accept \/ Close \/ Expire
Next == Server \/ Tick \/ \E p \in Peers : Dial(p) \/ Ask(p) \/ Dribble(p)
Spec == Init /\ [][Next]_vars /\ WF_vars(Server)

TypeOK == /\ place \in [Peers -> {"Out", "Line", "Held"}] /\ age \in [Peers -> 0..Limit]
          /\ span \in [Peers -> 0..Limit + 1]
          /\ {partial, asked} \subseteq [Peers -> BOOLEAN]
          /\ cut \subseteq Peers
          /\ phase \in {"Wait", "Accept", "Close", "Answered"} /\ fresh \subseteq Held
          /\ Cardinality(Held) <= Table
(* No sender keeps a place with one frame for longer than the limit. *)
FrameBounded == \A p \in Held : partial[p] => span[p] <= Limit
(* A full table is never a reason to close a newcomer unheard. *)
NobodyTurnedAway ==
    [][\A p \in Peers : place[p] = "Line" => place'[p] \in {"Line", "Held"}]_vars
(* Whoever is displaced had every request read that arrived before the turn. *)
HeardBeforeDisplaced == cut = {}
(* A completed frame remains pending until a server turn. *)
AskPending == [][\A p \in Peers : Ask(p) => asked'[p] /\ (\A q \in Peers \ {p} : asked'[q] = asked[q])]_vars
TakenIn == \A p \in Peers : (place[p] = "Line") ~> (place[p] = "Held")
====
