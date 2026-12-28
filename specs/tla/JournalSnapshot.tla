-------------------------- MODULE JournalSnapshot --------------------------
EXTENDS Naturals, TLC, Sequences
\* One run after two flushed events. Keys are sequence numbers, not a cursor.
\* Each successful locked SyncAll is observed after loss of unsynced bytes.
\* Payload 0 means absent, 3 denotes an oversized replacement (pre-batch).
\* No fairness, concurrent readers or mid-I/O failure assumptions.
VARIABLES durable, prior, key, payload, refused
vars == <<durable, prior, key, payload, refused>>
Init == /\ durable = <<0,0>> /\ prior = durable
        /\ key = 1 /\ payload = 0 /\ refused = FALSE
PutSnapshot(k,p) ==
    /\ key' = k /\ payload' = p /\ prior' = durable
    /\ refused' = (p = 3)
    /\ durable' = IF refused' THEN durable ELSE [durable EXCEPT ![k] = p]
Pair(v) == ToString(v[1]) \o "|" \o ToString(v[2])
Next == /\ ((\E k,p \in 1..2 : PutSnapshot(k,p))
            \/ (durable = <<1,2>> /\ PutSnapshot(1,3)))
        /\ PrintT("VBROW:" \o Pair(prior') \o "|" \o ToString(key') \o "|"
                  \o ToString(payload') \o "|" \o Pair(durable') \o "|" \o ToString(refused'))
Spec == Init /\ [][Next]_vars
TypeOK == durable \in [1..2 -> 0..2] /\ refused \in BOOLEAN /\ key \in 1..2
Published == payload < 3 => ~refused /\ durable[key] = payload
Isolated == durable[3-key] = prior[3-key]
RefusalAtomic == payload = 3 => refused /\ durable = prior
=============================================================================
