---- MODULE HydrationSignals ----
EXTENDS Sequences, TLC
\* One live step. Bad targets refer to a missing step, not to this one.
\* Repeated edges include duplicate schedules and timeout after suspension.
VARIABLES before, op, mark, result
vars == <<before, op, mark, result>>
Terminal == {"Succeeded", "Failed", "Skipped", "Cancelled"}
States == Terminal \cup {"Pending", "Running", "Waiting", "Asking"}
Ops == {"Wait", "Ask", "Timeout", "BadWait", "BadAsk", "BadTimeout", "Other"}
ReadError == "step_state read failed"
WaitError == "mark_waiting failed"
AskError == "mark_asking failed"
TimeoutError == "could not mark timed-out Ask failed"

Init == /\ mark \in States /\ before = mark /\ op = "Init" /\ result = "None"
\* Pending can always enter Running. An already suspended step accepts
\* only its own suspension, but either suspension can return to Running.
Ready(s) == IF s = "Pending" THEN "Running" ELSE s
Decide(s, a) ==
    CASE a = "Other" -> "NotApplicable"
      [] a \in {"BadAsk", "BadWait"} -> ReadError
      [] a = "BadTimeout" -> TimeoutError
      [] a = "Wait" -> IF Ready(s) \in {"Running", "Waiting"} THEN "Executed" ELSE WaitError
      [] a = "Ask" -> IF Ready(s) \in {"Running", "Asking"} THEN "Executed" ELSE AskError
      [] OTHER -> IF s \in Terminal THEN TimeoutError ELSE "Executed"
Target(a) == CASE a = "Wait" -> "Waiting" [] a = "Ask" -> "Asking" [] OTHER -> "Failed"
Next == /\ before' = mark /\ op' \in Ops
        /\ result' = Decide(mark, op')
        /\ mark' = IF result' = "Executed" THEN Target(op') ELSE mark
        /\ PrintT("VBROW:" \o before' \o "|" \o op' \o "|" \o mark' \o "|" \o result')
Spec == Init /\ [][Next]_vars
TypeOK == /\ before \in States /\ mark \in States /\ op \in Ops \cup {"Init"}
          /\ result \in {"Executed", "NotApplicable", "None", ReadError, WaitError, AskError, TimeoutError}
RefusalAtomic == result # "Executed" => mark = before
WaitRule == op = "Wait" => IF before \in Terminal \cup {"Asking"}
    THEN result = WaitError ELSE <<mark, result>> = <<"Waiting", "Executed">>
AskRule == op = "Ask" => IF before \in Terminal \cup {"Waiting"}
    THEN result = AskError ELSE <<mark, result>> = <<"Asking", "Executed">>
TimeoutRule == op = "Timeout" => IF before \in {"Pending", "Running", "Waiting", "Asking"}
    THEN <<mark, result>> = <<"Failed", "Executed">> ELSE result = TimeoutError
MissingTarget == /\ op \in {"BadWait", "BadAsk"} => result = ReadError
                 /\ op = "BadTimeout" => result = TimeoutError
Unrelated == op = "Other" => result = "NotApplicable"
====
