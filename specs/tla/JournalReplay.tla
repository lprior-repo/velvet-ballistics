---- MODULE JournalReplay ----
EXTENDS Naturals, Sequences, TLC
\* One recovery call. Full prefixes have no scheduled actions. A snapshot covers
\* sequence 1. F and G are another run's rows at sequences 2 and 3 respectively.
VARIABLES mode, path, policy, abi, count, intact, result
vars == <<mode, path, policy, abi, count, intact, result>>
Init == /\ result = "Ready" /\ count = 0 /\ intact = TRUE
        /\ \/ /\ mode = "Full" /\ path \in {"Empty","Accepted","Pinned","Unverified"}
              /\ policy \in {"None","Match","Wrong"} /\ abi \in {"None","Required"}
           \/ /\ mode = "Tail" /\ path = "-" /\ policy = "-" /\ abi = "-"

Number(c) == CASE c = "1" -> 1 [] c \in {"2","F"} -> 2 [] c \in {"3","G"} -> 3 [] OTHER -> 4
AppendRow(c) ==
    /\ mode = "Tail" /\ result = "Ready" /\ count < 2
    /\ path' = path \o c /\ count' = count + 1
    /\ intact' = (intact /\ c \notin {"F","G"} /\ Number(c) = count + 2)
    /\ UNCHANGED <<mode,policy,abi,result>>

FullRead == CASE path = "Empty" -> "Missing"
              [] path # "Empty" -> IF policy # "None" /\ (path # "Pinned" \/ policy # "Match")
                                    THEN "Policy"
                                    ELSE IF abi = "Required" THEN "Abi" ELSE "Read"
Recover ==
    /\ result = "Ready"
    /\ result' = IF mode = "Full" THEN FullRead ELSE IF intact THEN "Read" ELSE "Diverged"
    /\ UNCHANGED <<mode,path,policy,abi,count,intact>>
    /\ PrintT("VBROW:" \o mode \o "|" \o path \o "|" \o policy \o "|" \o abi \o "|" \o result')
Next == Recover \/ (\E c \in {"1","2","3","4","F","G"}: AppendRow(c))
                \/ (result # "Ready" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

\* The only successful tails are prefixes of this run's suffix 2,3.
ExactSuffix == mode = "Tail" /\ result # "Ready" =>
    result = (IF path \in {"-","-2","-23"} THEN "Read" ELSE "Diverged")
Authorized == policy = "None" \/ <<path,policy>> = <<"Pinned","Match">>
FullRefusal == mode = "Full" /\ result # "Ready" =>
    /\ (result = "Missing") = (path = "Empty")
    /\ (result = "Policy") = (path # "Empty" /\ ~Authorized)
    /\ (result = "Abi") = (path # "Empty" /\ Authorized /\ abi = "Required")
    /\ (result = "Read") = (path # "Empty" /\ Authorized /\ abi = "None")
====
