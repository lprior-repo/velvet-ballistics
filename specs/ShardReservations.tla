---- MODULE ShardReservations ----
EXTENDS Naturals, FiniteSets

\* Three immutable admission budgets on a single writer. Bound the projection
\* to active-run count, cost units and executable steps. No shared quotas,
\* unbudgeted runs or arithmetic overflow. Persistence failure here implies
\* the admission was not published. The caller reapplies the same limits
\* to a fresh shard before recovery. Rust defaults to no aggregate limit.
\* Reuse after release models a new lifetime with the same budget. Storage
\* identity checks and the command queue are outside the projection.
Runs == 1..3
Cost == <<1, 2, 3>>
Steps == <<3, 1, 2>>
\* The runtime fixture overrides Steps only. Each compiled workflow is charged
\* one 32,768-step unit. One Do with 0, 1 or 2 retries yields Cost above.
RuntimeSteps == <<1, 1, 1>>
Wide == [runs |-> 3, maxCost |-> 6, maxSteps |-> 6]
Limits == [runs : {1, 3}, maxCost : {2, 6}, maxSteps : {2, 6}]

VARIABLES phase, owners, durable, count, cost, steps, capacity, refused
ledger == <<phase, owners, durable, count, cost, steps, capacity>>
vars == <<ledger, refused>>
Staged == {r \in Runs : phase[r] = "staged"}
Idle == Staged = {}
Fits(n, c, s, cap) == n <= cap.runs /\ c <= cap.maxCost /\ s <= cap.maxSteps
FitsRun(r) == Fits(count + 1, cost + Cost[r], steps + Steps[r], capacity)

Init ==
    /\ phase = [r \in Runs |-> "new"]
    /\ owners = {}
    /\ durable = {}
    /\ count = 0
    /\ refused = FALSE
    /\ cost = 0
    /\ steps = 0
    /\ capacity = Wide

Reserve(r, destination) ==
    /\ Idle
    /\ r \notin owners
    /\ FitsRun(r)
    /\ owners' = owners \cup {r}
    /\ count' = count + 1
    /\ cost' = cost + Cost[r]
    /\ steps' = steps + Steps[r]
    /\ phase' = [phase EXCEPT ![r] = destination]
    /\ UNCHANGED <<capacity, durable>>

Submit(r) == phase[r] \in {"new", "released"} /\ Reserve(r, "staged")
Retry(r) == phase[r] = "failed" /\ Reserve(r, "staged")
Recover(r) == phase[r] = "recoverable" /\ Reserve(r, "active")

Persist(r) ==
    /\ r \in Staged
    /\ phase' = [phase EXCEPT ![r] = "active"]
    /\ durable' = durable \cup {r}
    /\ UNCHANGED <<owners, count, cost, steps, capacity>>

Debit(r, destination) ==
    /\ owners' = owners \ {r}
    /\ count' = count - 1
    /\ durable' = durable \ {r}
    /\ cost' = cost - Cost[r]
    /\ steps' = steps - Steps[r]
    /\ phase' = [phase EXCEPT ![r] = destination]
    /\ UNCHANGED capacity

FailPersistence(r) == r \in Staged /\ Debit(r, "failed")
Release(r) == Idle /\ phase[r] = "active" /\ Debit(r, "released")

Adjust(cap) ==
    /\ Idle
    /\ Fits(count, cost, steps, cap)
    /\ capacity' = cap
    /\ UNCHANGED <<phase, owners, durable, count, cost, steps>>

\* Record refusal separately from successful operations so that a rejected
\* shrink, duplicate or overcommit cannot silently change even a valid ledger.
Refuse ==
    /\ Idle
    /\ (\/ \E r \in Runs : r \in owners \/ ~FitsRun(r)
        \/ \E cap \in Limits : ~Fits(count, cost, steps, cap))
    /\ refused' = TRUE
    /\ UNCHANGED ledger

\* Restart ends after the Rust caller reapplies the old limit to the fresh
\* shard, before the first recovery. The journal does not store this limit.
Restart ==
    /\ Idle
    /\ owners # {}
    /\ phase' = [r \in Runs |-> IF phase[r] = "active" THEN "recoverable" ELSE phase[r]]
    /\ owners' = {}
    /\ count' = 0
    /\ cost' = 0
    /\ steps' = 0
    /\ UNCHANGED <<capacity, durable>>

Accepted ==
    \/ \E r \in Runs : Submit(r) \/ Retry(r) \/ Persist(r) \/ FailPersistence(r)
                        \/ Release(r) \/ Recover(r)
    \/ \E cap \in Limits : Adjust(cap)
    \/ Restart
Next == Refuse \/ (Accepted /\ refused' = FALSE)
Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ phase \in [Runs -> {"new", "staged", "failed", "active", "released", "recoverable"}]
    /\ owners \subseteq Runs
    /\ durable \subseteq Runs
    /\ count \in Nat
    /\ refused \in BOOLEAN
    /\ Cardinality(Staged) <= 1
    /\ cost \in Nat /\ steps \in Nat
    /\ capacity \in Limits

ExactOwnership == owners = {r \in Runs : phase[r] \in {"active", "staged"}}
DurableAdmissions == durable = {r \in Runs : phase[r] \in {"active", "recoverable"}}
ExactCount == count = Cardinality(owners)
Charge(r, amount) == IF r \in owners THEN amount[r] ELSE 0
Total(amount) == Charge(1, amount) + Charge(2, amount) + Charge(3, amount)
ExactUsage == cost = Total(Cost) /\ steps = Total(Steps)
WithinCapacity == Fits(count, cost, steps, capacity)
RefusalPreservesLedger == [][refused' => UNCHANGED ledger]_vars
\* Detect the transition by its observable effect, independently of Restart's
\* own capacity assignment, so a reset to a wider limit violates the property.
RestartPreservesCapacity ==
    [][(\E r \in Runs : phase[r] = "active" /\ phase'[r] = "recoverable")
       => UNCHANGED capacity]_vars
====
