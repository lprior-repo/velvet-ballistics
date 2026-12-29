---- MODULE CompilePublication ----
EXTENDS Sequences, TLC
\* One atomic_write, starting with a missing output or an existing complete file.
\* A crash stops the process, not the disk. Only SyncDir certifies the new name.
VARIABLES initial, pc, stage, visible, fileSynced, durable, result
vars == <<initial, pc, stage, visible, fileSynced, durable, result>>

Init == /\ initial \in {"Absent", "Old"}
        /\ pc = "Create" /\ stage = "Absent" /\ visible = initial
        /\ fileSynced = FALSE /\ durable = initial /\ result = "Running"

Create == /\ pc = "Create" /\ pc' = "Write" /\ stage' = "Empty"
          /\ UNCHANGED <<visible, fileSynced, durable>>
Write == /\ pc = "Write" /\ pc' = "SyncFile" /\ stage' = "New"
         /\ UNCHANGED <<visible, fileSynced, durable>>
SyncFile == /\ pc = "SyncFile" /\ pc' = "Rename" /\ fileSynced' = TRUE
            /\ UNCHANGED <<visible, stage, durable>>
Rename == /\ pc = "Rename" /\ pc' = "SyncDir"
          /\ visible' = stage /\ stage' = "Absent"
          /\ UNCHANGED <<fileSynced, durable>>
SyncDir == /\ pc = "SyncDir" /\ pc' = "Return" /\ durable' = visible
           /\ UNCHANGED <<visible, stage, fileSynced>>

\* Errors unwind an owned temporary. SIGKILL leaves it behind. A failed
\* directory sync cannot roll back a rename which has already succeeded.
Stop(reason) ==
    /\ result' = reason
    /\ stage' = IF reason = "Error" THEN "Absent" ELSE stage
    /\ UNCHANGED <<initial, pc, visible, fileSynced, durable>>
    /\ PrintT("VBROW:" \o initial \o "|" \o reason \o "|" \o pc \o "|" \o visible \o "|" \o stage')

Next == IF result # "Running" THEN UNCHANGED vars ELSE
        \/ (/\ Create \/ Write \/ SyncFile \/ Rename \/ SyncDir
            /\ UNCHANGED <<initial, result>>)
        \/ Stop("Crash")
        \/ (pc # "Return" /\ Stop("Error"))
        \/ (pc = "Return" /\ Stop("Success"))

AtomicVisibility == IF pc \in {"SyncDir", "Return"}
                    THEN visible = "New" /\ fileSynced /\ stage = "Absent"
                    ELSE visible = initial
Acknowledged == result = "Success" => durable = "New" /\ fileSynced
Cleanup == result = "Error" => stage = "Absent"
====
