---- MODULE ShardOwnership ----
EXTENDS Integers, FiniteSets

CONSTANTS RunId, ShardId
ASSUME /\ IsFiniteSet(RunId) /\ RunId \subseteq Nat
       /\ IsFiniteSet(ShardId) /\ ShardId # {}
       /\ ShardId = 0..(Cardinality(ShardId) - 1)

\* Ownership means routing custody, initially a pending queue and then a
\* resident run. Only pending queues migrate. Shard zero is a real owner.
Unassigned == -1
VARIABLES run_owner, shard_runs, phase, pending_transfers
vars == <<run_owner, shard_runs, phase, pending_transfers>>

Init ==
    /\ run_owner = [run \in RunId |-> Unassigned]
    /\ shard_runs = [shard \in ShardId |-> {}]
    /\ phase = [run \in RunId |-> "Unassigned"]
    /\ pending_transfers = {}

AssignShard(run, shard) ==
    /\ pending_transfers = {}
    /\ phase[run] = "Unassigned"
    /\ shard = run % Cardinality(ShardId)
    /\ run_owner' = [run_owner EXCEPT ![run] = shard]
    /\ shard_runs' = [shard_runs EXCEPT ![shard] = @ \cup {run}]
    /\ phase' = [phase EXCEPT ![run] = "Queued"]
    /\ UNCHANGED pending_transfers

Activate(run) ==
    /\ pending_transfers = {}
    /\ phase[run] = "Queued"
    /\ phase' = [phase EXCEPT ![run] = "Active"]
    /\ UNCHANGED <<run_owner, shard_runs, pending_transfers>>

\* A migration holds exclusive access to the runtime. The source retains
\* custody of the whole staged queue until commit or successful rollback.
QueuedAt(source) == {id \in shard_runs[source] : phase[id] = "Queued"}

InitiateTransfer(run, new_shard) ==
    /\ pending_transfers = {}
    /\ phase[run] = "Queued"
    /\ LET source == run_owner[run] IN
       /\ source # new_shard
       /\ run \in shard_runs[source]
       /\ pending_transfers' = {<<id, source, new_shard>> : id \in QueuedAt(source)}
    /\ UNCHANGED <<run_owner, shard_runs, phase>>

CompleteTransfer(run, new_shard) ==
    /\ <<run, run_owner[run], new_shard>> \in pending_transfers
    /\ LET source == run_owner[run]
           moving == {id \in RunId : <<id, source, new_shard>> \in pending_transfers}
       IN /\ run_owner' = [id \in RunId |-> IF id \in moving THEN new_shard ELSE run_owner[id]]
          /\ shard_runs' = [shard_runs EXCEPT ![source] = @ \ moving, ![new_shard] = @ \cup moving]
    /\ pending_transfers' = {}
    /\ UNCHANGED phase

AbortTransfer ==
    /\ pending_transfers # {}
    /\ pending_transfers' = {}
    /\ UNCHANGED <<run_owner, shard_runs, phase>>

Next ==
    \/ \E run \in RunId, shard \in ShardId :
          \/ AssignShard(run, shard)
          \/ InitiateTransfer(run, shard)
          \/ CompleteTransfer(run, shard)
    \/ \E run \in RunId : Activate(run)
    \/ AbortTransfer
    \/ /\ \A run \in RunId : phase[run] = "Active"
       /\ UNCHANGED vars

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ run_owner \in [RunId -> ShardId \cup {Unassigned}]
    /\ shard_runs \in [ShardId -> SUBSET RunId]
    /\ phase \in [RunId -> {"Unassigned", "Queued", "Active"}]
    /\ pending_transfers \subseteq RunId \X ShardId \X ShardId

SingleOwner ==
    \A run \in RunId :
        /\ (phase[run] = "Unassigned") <=> (run_owner[run] = Unassigned)
        /\ \A shard \in ShardId : (run \in shard_runs[shard]) <=> (run_owner[run] = shard)

RunOnExactlyOneShard ==
    \A run \in RunId :
        Cardinality({shard \in ShardId : run \in shard_runs[shard]})
            = (IF phase[run] = "Unassigned" THEN 0 ELSE 1)

\* Reconstruct the entire expected batch independently from the owner map.
NoPendingTransferConflict ==
    \/ pending_transfers = {}
    \/ \E source, target \in ShardId :
          /\ source # target
          /\ pending_transfers =
                {<<id, source, target>> : id \in {run \in RunId :
                    phase[run] = "Queued" /\ run_owner[run] = source}}

\* A change of owner needs a matching prior intent. A staged batch commits
\* in full or preserves the source. Activation permanently fixes ownership.
TransferConsistency ==
    [][/\ \A run \in RunId :
              /\ (phase[run] = "Active" => phase'[run] = "Active")
              /\ (run_owner'[run] # run_owner[run] =>
                     IF phase[run] = "Unassigned"
                     THEN phase'[run] = "Queued" /\ run_owner'[run] = run % Cardinality(ShardId)
                     ELSE <<run, run_owner[run], run_owner'[run]>> \in pending_transfers)
       /\ pending_transfers # {} =>
              /\ pending_transfers' = {}
              /\ UNCHANGED phase
              /\ \/ UNCHANGED run_owner
                 \/ \A <<run, source, target>> \in pending_transfers : run_owner'[run] = target
      ]_vars

====
