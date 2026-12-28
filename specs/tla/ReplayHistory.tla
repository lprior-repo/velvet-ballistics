---- MODULE ReplayHistory ----
\* Complement ReplayOrder's admissible journal walks with actual frame effects.
\* Bounded compiled programs. A cell is '-' (absent), or a typed value prefixed
\* by c/s (clean/secret). Lists retain each element's independent label.
EXTENDS Naturals, Sequences, TLC
VARIABLES program, tick, x
vars == <<program,tick,x>>
Programs == {"True","False","Missing","Retry"}
Frame(input) == [pc |-> 0, charged |-> 0, slots |-> <<input,"-","-","-","-","-">>,
                 flight |-> 0, page |-> 0, marks |-> "-", result |-> "go"]
Seed == CASE program = "True" -> Frame("sT")
          [] program = "False" -> Frame("sF")
          [] OTHER -> Frame("-")
p == x.pc
s == x.slots
Go(q) == [x EXCEPT !.pc = q, !.charged = @ + 1]
Put(q,i,v) == [Go(q) EXCEPT !.slots[i+1] = v]
Stop == [Go(p) EXCEPT !.result = "end"]
Refuse == [x EXCEPT !.result = "refused"]
\* Constant, copy, expression, aggregate stores, then two independent choices.
Scalar == CASE p = 0 -> Put(1,1,"c7")
            [] p = 1 -> IF s[1] = "-" THEN Refuse ELSE Put(2,2,s[1])
            [] p = 2 -> Put(3,3,s[3])
            [] p = 3 -> Put(4,4,"s[" \o s[2] \o s[4] \o "]")
            [] p = 4 -> Put(5,5,"s{0:" \o s[3] \o "}")
            [] p = 5 -> Go(IF s[3] = "sT" THEN 6 ELSE 7)
            [] p = 6 -> Go(7)
            [] p = 7 -> Go(IF s[4] = "sT" THEN 8 ELSE 9)
            [] p = 8 -> Go(9)
            [] p = 9 -> Stop
Retry == CASE p = 0 -> Put(IF x.charged < 2 THEN 1 ELSE 2,1,
                            IF s[2] = "-" THEN "c1" ELSE "c2")
           [] p = 1 -> Go(0)
           [] p = 2 -> Stop
Step == CASE program = "Retry" -> Retry
          [] OTHER -> Scalar
Init == /\ program \in Programs /\ tick = 0 /\ x = Seed
Cells(a) == a[1] \o "," \o a[2] \o "," \o a[3] \o "," \o a[4] \o "," \o a[5] \o "," \o a[6]
Export == PrintT("VBROW:" \o program \o "|" \o ToString(tick') \o "|" \o ToString(x'.pc)
            \o "|" \o ToString(x'.charged) \o "|" \o Cells(x'.slots) \o "|" \o ToString(x'.flight)
            \o "|" \o ToString(x'.page) \o "|" \o x'.marks \o "|" \o x'.result)
Advance == /\ x.result = "go" /\ x' = Step /\ tick' = tick + 1
           /\ UNCHANGED program /\ Export
Next == Advance \/ (x.result # "go" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
\* Independent schedules include Finish's charge and the uncharged refusal.
ScalarHistory == program \in {"True","False","Missing"} =>
    /\ x.charged = IF x.result = "refused" THEN 1 ELSE tick
    /\ p = (CASE program = "True" -> <<0,1,2,3,4,5,6,7,8,9,9>>
             [] program = "False" -> <<0,1,2,3,4,5,7,9,9>>
             [] OTHER -> <<0,1,1>>)[tick+1]
    /\ tick > 0 => s[2] = "c7"
    /\ program = "Missing" /\ tick = 2 => x.result = "refused" /\ s[3] = "-"
    /\ p >= 2 => s[3] = s[1]
    /\ p >= 3 => s[4] = s[1]
    /\ p >= 4 => s[5] = "s[c7" \o s[1] \o "]"
    /\ p >= 5 => s[6] = "s{0:" \o s[1] \o "}"
RetryBound == program = "Retry" =>
    /\ p = <<0,1,0,2,2>>[tick+1]
    /\ tick > 0 => s[2] = IF tick < 3 THEN "c1" ELSE "c2"
====
