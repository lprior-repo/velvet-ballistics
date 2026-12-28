---- MODULE ReplayHistory ----
\* Complement ReplayOrder's admissible journal walks with actual frame effects.
\* Bounded compiled programs. A cell is '-' (absent), or a typed value prefixed
\* by c/s (clean/secret). Lists retain each element's independent label.
EXTENDS Naturals, Sequences, TLC
VARIABLES program, tick, x
vars == <<program,tick,x>>
Programs == {"True","False","Missing","Retry","Pages","Empty","Each","Reduce","Repeat","Together","First","All","Fan","Trace","Lane","Denied","Boundary","Failure","Wrong"}
Frame(input) == [pc |-> 0, charged |-> 0, slots |-> <<input,"-","-","-","-","-">>,
                 flight |-> 0, page |-> 0, marks |-> "-", result |-> "go"]
Seed == CASE program = "True" -> Frame("sT")
          [] program = "False" -> Frame("sF")
          [] program = "Empty" -> Frame("s[]")
          [] program \in {"Pages","Each","Reduce"} -> Frame("s[c3s5]")
          [] program = "Repeat" -> Frame("s9")
          [] program \in {"Failure","Wrong"} -> Frame("s9")
          [] program \in {"Together","First","All"} -> Frame("s9")
          [] program \in {"Fan","Trace"} -> Frame("s[c3s5]")
          [] program \in {"Lane","Denied"} -> [Frame("s[c3s5]") EXCEPT !.pc = 1, !.marks = IF program = "Denied" THEN "PS" ELSE "-"]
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
\* The source is the first list allocated (id 0). Both cursor loops expose
\* their state as an actual pair of clean tokens within a labelled list.
Paged == {"Pages","Empty"}
Source == "s[c3s5]"
Page(i) == [Put(1,1,IF i = 1 THEN "s[c3]" ELSE "s[s5]") EXCEPT !.page = i]
Collect == CASE p = 0 -> IF s[1] = "s[]" THEN Put(3,1,"s[]") ELSE Page(1)
             [] p = 1 -> Go(2)
             [] p = 2 -> IF x.page < 2 THEN Page(x.page+1)
                          ELSE [Put(3,1,s[1]) EXCEPT !.page = 0]
             [] p = 3 -> Put(4,2,s[2])
             [] p = 4 -> Stop
Item(i) == IF i = 1 THEN "s3" ELSE "s5"
Each == program = "Each"
Visit(i) == [Put(1,1,"s[c0c" \o ToString(i) \o "]") EXCEPT !.slots[IF Each THEN 3 ELSE 1] = Item(i)]
Iterate == CASE p = 0 -> IF Each THEN Visit(1) ELSE [Visit(1) EXCEPT !.slots[3] = "c7"]
             [] p = 1 -> IF Each THEN Go(2) ELSE Put(2,2,s[1])
             [] p = 2 -> IF s[2] = "s[c0c1]" THEN Visit(2) ELSE Go(3)
             [] p = 3 -> Put(4,3,IF Each THEN s[1] ELSE s[3])
             [] p = 4 -> Stop
\* max=2 occupies the upper 32 bits; only the low counter changes.
Repeat == CASE p = 0 -> Put(1,1,"c8589934592")
            [] p = 1 -> Go(2)
            [] p = 2 -> IF s[2] = "c8589934592" THEN Put(1,1,"c8589934593")
                        ELSE Put(3,1,"c8589934594")
            [] p = 3 -> Put(4,2,s[1])
            [] p = 4 -> Stop
\* Together reserves both branches until join. The output doubles as the
\* current result. Concurrent groups instead charge only their lane bodies.
Together == CASE p = 0 -> [Put(1,1,"c[]") EXCEPT !.flight = @ + 2]
              [] p = 1 -> Put(2,2,s[1])
              [] p = 2 -> Put(3,1,"s[" \o s[3] \o "]")
              [] p = 3 -> Put(4,2,"c7")
              [] p = 4 -> LET a == "s[" \o s[1] \o s[3] \o "]" IN
                          [Put(5,2,a) EXCEPT !.slots[2] = a, !.flight = @ - 2]
              [] p = 5 -> Stop
Jump(q) == [x EXCEPT !.pc = q]
Fixed == CASE p = 0 -> IF program = "First"
                         THEN [Put(5,1,s[1]) EXCEPT !.slots[4] = s[1]]
                         ELSE [Put(5,1,s[1]) EXCEPT !.charged = @ + 1, !.slots[3] = "c7",
                               !.slots[4] = "s[" \o s[1] \o "c7]"]
           [] p = 5 -> Jump(6)
           [] p = 6 -> Stop
\* A one-node lane returns its item. Receipt authority is represented as
\* owner/body marks; pending rearm is a distinct observable transition.
Fan == CASE p = 0 -> [Jump(2) EXCEPT !.slots[2] = Item(2), !.slots[3] = "s[" \o Item(1) \o Item(2) \o "]"]
         [] p = 1 -> Jump(2)
         [] p = 2 -> Jump(3)
         [] p = 3 -> Stop
Trace == CASE p = 0 -> [Jump(1) EXCEPT !.slots[2] = Item(1), !.slots[3] = "s[]", !.marks = "SP"]
           [] p = 1 -> CASE x.marks = "SS" -> [x EXCEPT !.marks = "SP"]
                         [] x.marks = "PS" -> Refuse
                         [] s[3] = "s[]" -> [x EXCEPT !.marks = "SS", !.slots[2] = Item(2), !.slots[3] = "s[" \o s[2] \o "]"]
                         [] OTHER -> [Jump(2) EXCEPT !.marks = "SS", !.slots[3] = "s[s3" \o s[2] \o "]"]
           [] p = 2 -> Jump(3)
           [] p = 3 -> Stop
\* Rebuild successive durable prefixes. At the target itself a suspension
\* consumes no receipt; a deterministic target executes. Ask resume and Wait
\* are separate boundaries, so stopping at Wait does not charge it yet.
Boundary == CASE tick = 0 -> [x EXCEPT !.slots[1] = "s9"]
              [] tick = 1 -> Put(1,1,"s8")
              [] tick = 2 -> [Put(3,2,"s6") EXCEPT !.slots[4] = "s6", !.charged = @+1, !.marks = "PS"]
              [] tick = 3 -> x
              [] tick = 4 -> [Go(4) EXCEPT !.charged = @+1, !.marks = "PSPS", !.result = "end"]
\* A receipt crossing the join abandons the open scope, but a bad receipt
\* may neither release the reservation nor scribble on the error slot.
Failure == CASE p = 0 -> [Put(1,1,"c[]") EXCEPT !.flight = 1, !.marks = "SP"]
             [] p = 1 -> IF program = "Wrong" THEN Refuse ELSE
                         [Jump(3) EXCEPT !.flight = @-1, !.slots[3] = "c" \o ToString(p), !.marks = "SF"]
             [] p = 3 -> Go(4)
             [] p = 4 -> Stop
Step == CASE program = "Retry" -> Retry
          [] program = "Boundary" -> Boundary
          [] program \in {"Failure","Wrong"} -> Failure
          [] program = "Together" -> Together
          [] program \in {"All","First"} -> Fixed
          [] program \in {"Fan","Lane"} -> Fan
          [] program \in {"Trace","Denied"} -> Trace
          [] program \in Paged -> Collect
          [] program \in {"Each","Reduce"} -> Iterate
          [] program = "Repeat" -> Repeat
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
LoopPath == program \in Paged \cup {"Each","Reduce","Repeat"} =>
    /\ tick = x.charged
    /\ p = (IF program = "Empty" THEN <<0,3,4,4>> ELSE <<0,1,2,1,2,3,4,4>>)[tick+1]
PagesOwned == program \in Paged =>
    /\ p \in {1,2} => (IF tick <= 2 THEN x.page = 1 /\ s[2] = "s[c3]"
                      ELSE x.page = 2 /\ s[2] = "s[s5]")
    /\ p >= 3 => x.page = 0 /\ s[2] = s[1]
    /\ p = 4 => s[3] = s[1]
CursorOrder == program \in {"Each","Reduce"} /\ tick > 0 =>
    /\ s[2] = IF tick < 3 THEN "s[c0c1]" ELSE "s[c0c2]"
    /\ s[IF Each THEN 3 ELSE 1] = IF tick < 3 THEN "s3" ELSE "s5"
    /\ ~Each => s[3] = IF tick = 1 THEN "c7" ELSE IF tick < 4 THEN "s3" ELSE "s5"
    /\ p = 4 => s[4] = IF Each THEN Source ELSE "s5"
AttemptBound == program = "Repeat" =>
    /\ p = 3 => s[2] = "c8589934594"
    /\ p = 4 => s[3] = "s9"
JoinBalance == program = "Together" =>
    /\ x.flight = IF p \in 1..4 THEN 2 ELSE 0
    /\ p = 3 => s[2] = "s[s9]"
    /\ p = 5 => s[2] = "s[s9c7]" /\ s[3] = s[2]
LaneResults == program \in {"First","All","Fan","Lane"} /\ tick > 0 =>
    /\ program = "First" => s[4] = "s9" /\ s[3] = "-" /\ x.charged <= 2
    /\ program = "All" => s[4] = "s[s9c7]" /\ x.charged >= 2
    /\ program = "Fan" => s[3] = "s[s3s5]" /\ s[2] = "s5"
    /\ program \in {"Fan","Lane"} => p = <<2,3,3>>[tick]
TraceOrder == program = "Trace" =>
    /\ tick = 1 => s[3] = "s[]" /\ s[2] = "s3"
    /\ tick \in {2,3} => s[3] = "s[s3]" /\ s[2] = "s5"
    /\ tick >= 4 => s[3] = "s[s3s5]" /\ p >= 2
RearmAuthority == /\ program = "Trace" => x.marks = <<"-","SP","SS","SP","SS","SS","SS">>[tick+1]
                  /\ program = "Denied" /\ tick > 0 => x.marks = "PS" /\ x.result = "refused"
PrefixReceipts == program = "Boundary" /\ tick > 0 =>
    /\ p = <<0,1,3,3,4>>[tick]
    /\ x.charged = <<0,1,3,3,5>>[tick]
    /\ s[1] = "s9" /\ s[2] = IF tick = 1 THEN "-" ELSE "s8"
    /\ s[3] = s[4] /\ s[3] = IF tick < 3 THEN "-" ELSE "s6"
    /\ x.marks = <<"-","-","PS","PS","PSPS">>[tick]
HandlerAuthority == program \in {"Failure","Wrong"} /\ tick >= 2 =>
    IF program = "Wrong" THEN x.result = "refused" /\ x.flight = 1 /\ x.marks = "SP" /\ s[3] = "-"
    ELSE x.flight = 0 /\ x.marks = "SF" /\ s[3] = "c1" /\ x.charged = tick-1 /\ p >= 3
====
