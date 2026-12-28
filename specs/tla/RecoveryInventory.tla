---- MODULE RecoveryInventory ----
EXTENDS Naturals, Sequences, TLC
VARIABLES layer, state, result
vars == <<layer, state, result>>
Boundaries == <<"None", "PendingAction", "OpenAsk", "OpenWaitEvent", "RetryTimer", "WaitingTimer", "TimedAsk">>
Steps == <<"Running", "Succeeded", "Failed", "Waiting", "Asking">>
Reasons == <<"slot_values", "slot_taint", "action_payloads", "pending_actions", "pending_timers", "pending_asks", "workflow_missing", "store_missing", "action_attempts_missing", "admission_missing", "collect_states_missing", "action_contracts_missing", "action_abi_digests_missing">>
Masks == 0..(2^Len(Reasons)-1)
Unclassified == Len(Reasons) + 1
Bad(m) == {i \in DOMAIN Reasons : (m \div (2^(i-1))) % 2 = 1}
Reason(m) == IF Bad(m) = {} THEN 0 ELSE CHOOSE i \in Bad(m) : \A j \in Bad(m) : i <= j
Cases == (DOMAIN Boundaries) \X (DOMAIN Steps) \X (0..1) \X (0..2) \X (0..1)
Bit(p) == IF p THEN 1 ELSE 0
Decision(s) == LET b == Boundaries[s[1]]
                   step == Steps[s[2]]
                   same == s[3] = 1
                   inRange == s[4] = 1
                   hasAction == s[5] = 1
                   ask == b \in {"OpenAsk", "TimedAsk"}
                   wait == b \in {"WaitingTimer", "OpenWaitEvent"}
               IN Bit(IF b = "PendingAction" THEN ~inRange ELSE hasAction)
                  + 2 * Bit((ask /\ ~inRange) \/ (step = "Asking" /\ ~(ask /\ same)))
                  + 4 * Bit((b = "WaitingTimer" /\ ~inRange) \/ (step = "Waiting" /\ ~(wait /\ same)))
Ordinal(s) == ((((s[1]-1)*Len(Steps)+s[2]-1)*2+s[3])*3+s[4])*2+s[5]
Identity(mask) == IF mask % 2 = 1 THEN 1
                  ELSE IF (mask \div 2) % 2 = 1 THEN 2
                  ELSE IF (mask \div 4) % 2 = 1 THEN 3
                  ELSE IF mask >= 8 THEN 4 ELSE 0
SeedCases == (0..15) \X (0..2) \X [1..3 -> 0..Len(Steps)]
SeedOrdinal(s) == (s[1]*3 + s[2])*216 + s[3][1]*36 + s[3][2]*6 + s[3][3]
SeedMask(s) ==
    LET present(k) == \E i \in DOMAIN s[3] : s[3][i] # 0 /\ Steps[s[3][i]] = k
    IN 8128 + (s[1] % 8) + 8 * Bit(s[1] >= 8 \/ s[2] > 0)
       + 16 * Bit(present("Waiting")) + 32 * Bit(present("Asking"))
Input == \/ /\ layer = "Flags" /\ state \in Masks
         \/ /\ layer = "Boundary" /\ state \in Cases
         \/ /\ layer = "Identity" /\ state \in 0..31
         \/ /\ layer = "Seed" /\ state \in SeedCases
Init == Input /\ result = Unclassified
Classify == /\ result = Unclassified /\ UNCHANGED <<layer,state>>
            /\ result' = CASE layer = "Flags" -> Reason(state)
                           [] layer = "Identity" -> Identity(state)
                           [] layer = "Seed" -> SeedMask(state)
                           [] OTHER -> Decision(state)
Next == Classify \/ (result # Unclassified /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Classify)
Classified == <> (result # Unclassified)
ReadOnly == [][UNCHANGED <<layer,state>>]_vars
Stable == [][result # Unclassified => UNCHANGED result]_vars
FlagsSafe == layer # "Flags" \/ result = Unclassified \/
    (IF result = 0 THEN state = 0
     ELSE result \in DOMAIN Reasons /\ state % (2^result) = 2^(result-1))
IdentitySafe == layer # "Identity" \/ result = Unclassified \/
    (CASE result = 0 -> state = 0
       [] result = 4 -> state \in {8,16,24}
       [] OTHER -> result \in 1..3 /\ state % (2^result) = 2^(result-1))
\* What a reported gap means, read off the recovered step and its boundary.
\* Nothing reported: whatever the step stands at is backed by a live boundary of
\* that same step. Something reported: a boundary really is absent or misplaced.
Backed(s, kinds) == Boundaries[s[1]] \in kinds /\ s[4] = 1
AskKinds == {"OpenAsk", "TimedAsk"}
BoundarySafe == layer # "Boundary" \/ result = Unclassified \/
    LET actionGap == result % 2 = 1
        askGap == (result \div 2) % 2 = 1
        timerGap == result >= 4
        at == Steps[state[2]]
        own == state[3] = 1
        boundary == Boundaries[state[1]]
    IN /\ result \in 0..7
       /\ ~askGap /\ at = "Asking" => Backed(state, AskKinds) /\ own
       /\ ~askGap /\ boundary \in AskKinds => state[4] = 1
       /\ askGap => at = "Asking" \/ boundary \in AskKinds
       /\ ~timerGap /\ at = "Waiting" => boundary \in {"WaitingTimer", "OpenWaitEvent"} /\ own
       /\ ~timerGap /\ boundary = "WaitingTimer" => state[4] = 1
       /\ timerGap => at = "Waiting" \/ boundary = "WaitingTimer"
       /\ ~actionGap => (boundary = "PendingAction" => state[4] = 1) /\ (state[5] = 1 => boundary = "PendingAction")
       /\ actionGap => state[5] = 1 \/ boundary = "PendingAction"
SeedSafe == layer # "Seed" \/ result = Unclassified \/
    /\ result \in 8128..8191
    /\ (\A i \in 1..3 : i \in Bad(result) <=> i \in Bad(state[1]))
    /\ (4 \in Bad(result) <=> (4 \in Bad(state[1]) \/ state[2] > 0))
    /\ (5 \in Bad(result) <=> 4 \in {state[3][i] : i \in 1..3})
    /\ (6 \in Bad(result) <=> 5 \in {state[3][i] : i \in 1..3})
Export == result = Unclassified \/
    PrintT(<<layer, CASE layer = "Boundary" -> Ordinal(state)
                      [] layer = "Seed" -> SeedOrdinal(state)
                      [] OTHER -> state, result>>)
====
