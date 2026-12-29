---- MODULE SharedQuota ----
EXTENDS Naturals, Sequences, TLC

CONSTANTS MaxUsage, MaxLimit
Shard == {1, 2}
Who == {"A", "B", "N"}
Max(a, b) == IF a >= b THEN a ELSE b

VARIABLES used, global, tenantLimit, globalLimit, checked, refused
ledger == <<used, global, tenantLimit, globalLimit>>
vars == <<ledger, checked, refused>>

Init == /\ used = [w \in Who |-> 0] /\ global = 0
        /\ tenantLimit = 2 /\ globalLimit = 2 /\ checked = TRUE /\ refused = FALSE

Code == ToString(used["A"]) \o "," \o ToString(used["B"]) \o "," \o ToString(used["N"])
        \o "," \o ToString(global) \o "," \o ToString(tenantLimit) \o "," \o ToString(globalLimit)
Emit(shard, op, who, x, y, result) ==
    PrintT("VBROW:" \o Code \o "|" \o ToString(shard) \o "|" \o op \o "|" \o who \o "|"
           \o ToString(x) \o "|" \o y \o "|" \o result \o "|" \o Code')
Excess(scope, value, limit) == "Quota" \o scope \o ":" \o ToString(value) \o ":" \o ToString(limit)

Reserve(shard, who, cost) ==
    LET total == global + cost
        subject == used[who] + cost
        result == CASE cost = 0 -> "Ok"
                    [] cost > 0 /\ total > globalLimit -> Excess("Global", total, globalLimit)
                    [] cost > 0 /\ total <= globalLimit /\ who # "N" /\ subject > tenantLimit
                       -> Excess("Tenant", subject, tenantLimit)
                    [] OTHER -> "Ok"
    IN /\ refused' = (result # "Ok")
       /\ UNCHANGED <<tenantLimit, globalLimit, checked>>
       /\ IF refused' THEN UNCHANGED <<used, global>>
          ELSE /\ used' = [used EXCEPT ![who] = subject] /\ global' = total
       /\ Emit(shard, "Reserve", who, cost, "-", result)

Release(shard, who, cost) ==
    LET result == IF global < cost \/ (who = "N" /\ used[who] < cost) THEN "UnderflowGlobal"
                  ELSE IF used[who] < cost THEN "UnderflowTenant" ELSE "Ok"
    IN /\ refused' = (result # "Ok")
       /\ UNCHANGED <<tenantLimit, globalLimit, checked>>
       /\ IF refused' THEN UNCHANGED <<used, global>>
          ELSE /\ used' = [used EXCEPT ![who] = @ - cost] /\ global' = global - cost
       /\ Emit(shard, "Release", who, cost, "-", result)

Limits(shard, tl, gl, validate) ==
    LET highest == Max(used["A"], used["B"])
        result == IF ~validate THEN "Ok"
                  ELSE IF global > gl THEN Excess("Global", global, gl)
                  ELSE IF highest > tl THEN Excess("Tenant", highest, tl) ELSE "Ok"
    IN /\ refused' = (result # "Ok")
       /\ UNCHANGED <<used, global>>
       /\ IF refused' THEN UNCHANGED <<tenantLimit, globalLimit, checked>>
          ELSE /\ tenantLimit' = tl /\ globalLimit' = gl /\ checked' = validate
       /\ Emit(shard, IF validate THEN "SetLimits" ELSE "SetShardLimits", "-", tl, ToString(gl), result)

Next == \E s \in Shard :
    \/ \E w \in Who, cost \in 0..2 : Reserve(s, w, cost) \/ Release(s, w, cost)
    \/ \E tl, gl \in 0..MaxLimit, validate \in BOOLEAN : Limits(s, tl, gl, validate)

\* Persistent callers retry per subject when success is repeatedly possible.
\* Neither operator intervention nor release of existing usage is fair.
PositiveReserve(w) == \E s \in Shard, cost \in 1..2 : Reserve(s, w, cost) /\ ~refused'
FairSpec == Init /\ [][Next]_vars /\ (\A w \in Who : SF_vars(PositiveReserve(w)))

TypeOK == /\ used \in [Who -> 0..MaxUsage] /\ global \in 0..MaxUsage
          /\ tenantLimit \in 0..MaxLimit /\ globalLimit \in 0..MaxLimit
          /\ checked \in BOOLEAN /\ refused \in BOOLEAN
NoQuotaOverdraft ==
    /\ global = used["A"] + used["B"] + used["N"]
    /\ checked => (Max(used["A"], used["B"]) <= tenantLimit /\ global <= globalLimit)
NoNewDebt == [][ /\ (global' > global => global' <= globalLimit)
                 /\ \A w \in {"A", "B"} : used'[w] > used[w] => used'[w] <= tenantLimit ]_vars
RefusalAtomicity == [][refused' => UNCHANGED <<ledger, checked>>]_vars
Room(w) == global < globalLimit /\ (w = "N" \/ used[w] < tenantLimit)
EventuallyReserved == \A w \in Who : ([]<>Room(w)) => ([]<>(used[w] > 0))
====
