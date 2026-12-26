---- MODULE IpcDurability ----
EXTENDS Naturals, TLC, Sequences

VARIABLES command, adapter, profile, capacity, cut, turn, active, queued, records, stable, cold
inputs == <<command, adapter, profile, capacity, cut>>
vars == <<inputs, turn, active, queued, records, stable, cold>>
(* Another run queues its rows after the drive, so the cancel finds a queue that
   is full or has one free row. The drive itself needs room for ten rows. *)
Shared == adapter = "direct" /\ profile = "Journaled"
OtherRows == 8
Held(t) == IF Shared /\ t \in 4..6 THEN OtherRows ELSE 0
Header == <<"Accepted", "Budget", "Compatibility", "Origin">>
Step == <<"Started", "Answer42", "Succeeded">>
Terminal == <<"Cancelled">>
Effects == Header \o Step \o Terminal
Finish == <<"Finishing", "FinishedStep", "Finished">>
Success == Header \o Step \o Finish
Init == /\ command \in {"SubmitRun", "SubmitRunInline"}
        /\ adapter \in {"socket", "direct", "network"} /\ profile \in {"Strict", "Journaled"}
        /\ capacity \in IF Shared THEN {15,16} ELSE {16}
        /\ cut \in 1..7 /\ turn = 0 /\ active = 0 /\ queued = 0
        /\ records = <<>> /\ stable = 0 /\ cold = FALSE
Refused == turn = 5 /\ Held(turn) + Len(records) - stable + Len(Terminal) > capacity
Operation == CASE turn = 0 -> "Mismatch" [] turn = 1 -> "Submit" [] turn = 2 -> "Duplicate"
               [] turn = 3 -> "Drive" [] turn = 4 -> "Cancel" [] turn = 5 -> "Commit" [] turn = 6 -> "Flush"
Result == CASE turn = 0 -> "CommandPayloadMismatch" [] turn \in {1,4} -> "AcceptedRun"
            [] turn = 2 -> "RunAlreadyExists"
            [] Refused -> "QueueFull" [] OTHER -> "Ok"
NewRows == CASE turn = 1 -> Header [] turn = 3 -> Step [] turn = 5 /\ ~Refused -> Terminal [] OTHER -> <<>>
Sync == profile = "Strict" \/ turn = 6 \/ (turn = 1 /\ adapter # "direct")
Delivery == IF adapter = "network" /\ turn = 1 THEN "Lost" ELSE "Observed"
RECURSIVE Encode(_)
Encode(s) == IF s = <<>> THEN "-" ELSE Encode(SubSeq(s,1,Len(s)-1)) \o "/" \o s[Len(s)]
Emit(op,result) == PrintT("VBROW:" \o command \o "|" \o adapter \o "|" \o profile \o "|" \o ToString(capacity)
    \o "|" \o ToString(cut) \o "|" \o ToString(turn) \o "|" \o op \o "|" \o result
    \o "|" \o (IF turn >= cut THEN "Observed" ELSE Delivery) \o "|" \o ToString(1000 * (turn+1))
    \o "|" \o ToString(active') \o "|" \o ToString(queued') \o "|" \o ToString(Len(records')-stable' + (IF cold' THEN 0 ELSE Held(turn')))
    \o "|" \o Encode(SubSeq(records',1,stable')))
Advance == /\ turn < cut /\ ~cold /\ turn' = turn + 1 /\ UNCHANGED <<inputs, cold>>
           /\ records' = records \o NewRows /\ stable' = IF Sync THEN Len(records') ELSE stable
           /\ queued' = IF turn = 4 THEN 1 ELSE 0
           /\ active' = CASE turn = 1 -> 1 [] turn = 5 /\ ~Refused -> 0 [] OTHER -> active
           /\ Emit(Operation,Result)
Reopen == /\ turn = cut /\ ~cold /\ cold' = TRUE /\ turn' = turn + 1 /\ UNCHANGED <<inputs, stable>>
          /\ records' = SubSeq(records,1,stable) /\ active' = 0 /\ queued' = 0 /\ Emit("Reopen","Ok")
Resumable == stable \in {4,7}
Recover == /\ cold /\ turn = cut + 1 /\ turn' = turn + 1
           /\ UNCHANGED <<inputs, active, records, stable, cold>>
           /\ queued' = IF Resumable THEN 1 ELSE 0
           /\ Emit("Recover", CASE stable = 0 -> "NoData" [] stable = 4 -> "ResumeEntry"
                                 [] stable = 7 -> "ResumeFinish" [] OTHER -> "Terminal")
Resume == /\ cold /\ queued + active = 1 /\ turn' = turn + 1 /\ UNCHANGED <<inputs, cold>>
          /\ queued' = 0 /\ active' = IF records = Header THEN 1 ELSE 0
          /\ records' = records \o (IF records = Header THEN Step ELSE Finish)
          /\ stable' = IF profile = "Strict" THEN Len(records') ELSE stable
          /\ Emit("Resume", IF active' = 1 THEN "Set" ELSE "Finished")
Seal == /\ cold /\ records = Success /\ stable < Len(records)
        /\ UNCHANGED <<inputs, cold, queued, active, records>>
        /\ stable' = Len(records) /\ turn' = turn + 1 /\ Emit("Flush", "Ok")
Done == cold /\ turn >= cut + 2 /\ stable = Len(records) /\ stable \in {0,8,10}
Service == Advance \/ Reopen \/ Recover \/ Resume \/ Seal
Next == Service \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Service)
Prefix == /\ stable \in 0..Len(records) /\ records \in {<<>>, Header, Header \o Step, Effects, Success}
          /\ (~cold => Held(turn) + Len(records) - stable <= capacity) /\ stable \in {0,4,7,8,10}
          /\ (cold /\ turn <= cut + 2 => stable = Len(records) /\ active = 0)
SubmitAck == (cut >= 2 /\ turn >= 2 /\ (profile = "Strict" \/ adapter # "direct")) => stable >= Len(Header)
CancelAck == (~cold /\ turn = 5) => active = 1 /\ queued = 1 /\ records = Header \o Step
AtomicStop == (~cold /\ turn >= 6) => ((active = 0) <=> records = Effects) /\ queued = 0
Recovery == cold => (queued = 1 <=> turn = cut + 2 /\ Resumable)
Restored == /\ (cold /\ active = 1 => records = Header \o Step /\ queued = 0)
            /\ (Done => active = 0 /\ queued = 0 /\ records \in {<<>>, Effects, Success})
            /\ (cold /\ turn > cut + 2 => records # Effects)
Progress == <>Done
====
