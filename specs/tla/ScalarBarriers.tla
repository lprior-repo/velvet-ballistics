---- MODULE ScalarBarriers ----
EXTENDS Naturals, Sequences, TLC

\* The live row path is Accepted, Budget, optional Origin, StepStarted.
\* D/G/X are duplicate, gap and foreign StepStarted probes. An invalid
\* sequence leaves the driver reusable. Late metadata fails at dispatch,
\* after the sequence was consumed. M/N/Z probe the sequence guard alone
\* at MAX-1, MAX and zero. No production driver state is injected.
CONSTANT Reopen, AllowGap, MixRuns, Wrap
VARIABLES path, pos, closed, started, origin, result
vars == <<path, pos, closed, started, origin, result>>
Paths == {"ABOS", "ABSO", "ADXGBOS", "ABGXDSO", "ABODXGS", "MNZ", "XA"}
Codes == {"A","B","O","S","D","X","G","M","N","Z"}
Allowed(s) == \E p \in Paths : Len(s) <= Len(p) /\ SubSeq(p,1,Len(s)) = s
Init == /\ path = "" /\ pos = 0 /\ closed = FALSE /\ started = FALSE /\ origin = FALSE /\ result = "Init"
\* Position is the next sequence number. 8 and 9 represent MAX-1 and MAX.
Number(e) == CASE e = "D" -> pos-1 [] e = "G" -> pos+1 [] e = "M" -> 8
               [] e = "N" -> 9 [] e = "Z" -> 0 [] OTHER -> pos
AppendRow(e) ==
    /\ Allowed(path \o e)
    /\ LET seq == Number(e)
           ok == (e # "X" \/ MixRuns) /\ (path = "" \/ seq = pos \/
                  (AllowGap /\ e = "G") \/ (Wrap /\ pos = 10 /\ seq = 0))
           execution == e \in {"S","X","G","D"}
           shut == IF ok THEN execution \/ (closed /\ ~Reopen) ELSE closed
       IN /\ path' = path \o e
          /\ pos' = IF ok THEN seq+1 ELSE pos
          /\ closed' = shut
          /\ origin' = (origin \/ (ok /\ e = "O" /\ ~shut))
          /\ started' = (started \/ (ok /\ e = "S"))
          /\ result' = IF ~ok THEN "Sequence" ELSE IF e = "O" /\ shut THEN "Dispatch" ELSE "Ok"
Next == \E e \in Codes : AppendRow(e)
Spec == Init /\ [][Next]_vars
Last(e) == path # "" /\ SubSeq(path, Len(path), Len(path)) = e
PrefixStaysClosed == started => closed
NoHole == (Last("G") \/ Last("D")) => result = "Sequence"
OneRun == Last("X") => result = "Sequence"
NoWrap == Last("Z") => pos = 10 /\ result = "Sequence"
Bit(b) == IF b THEN "1" ELSE "0"
Export == path = "" \/ PrintT("VBROW:" \o path \o "|" \o ToString(pos) \o "|" \o Bit(closed)
           \o Bit(started) \o Bit(origin) \o "|" \o result)
====
