---- MODULE TaintLattice ----
EXTENDS Integers, Naturals, Sequences, FiniteSets, TLC

TaintLevel == {"Clean", "DerivedFromSecret", "Secret", "Random", "TimeDependent"}
PairOperations == {"Join", "ExprAdd", "ExprAnd"}
AppendOperations == {"AppendIfTrue", "AppendIfFalse"}
FrameOperations == {"WriteEmpty", "Overwrite", "UpdateTaint", "WriteTaintEmpty",
                    "WriteOutOfBounds", "WriteTaintOutOfBounds"}
Operations == PairOperations \cup AppendOperations \cup FrameOperations

Rank(t) == CASE t = "Clean"             -> 0
              [] t = "Random"             -> 1
              [] t = "TimeDependent"      -> 2
              [] t = "DerivedFromSecret" -> 3
              [] t = "Secret"             -> 4
JoinTaint(a, b) == IF Rank(a) >= Rank(b) THEN a ELSE b
LatticeCommutative == \A a \in TaintLevel, b \in TaintLevel : JoinTaint(a, b) = JoinTaint(b, a)
LatticeAssociative == \A a, b, c \in TaintLevel : JoinTaint(JoinTaint(a, b), c) = JoinTaint(a, JoinTaint(b, c))
LatticeIdempotent == \A a \in TaintLevel : JoinTaint(a, a) = a
LatticeIdentity == \A a \in TaintLevel : JoinTaint(a, "Clean") = a
EvalExprTaintJoinCorrectness ==
    \A t1, t2 \in TaintLevel : JoinTaint(t1, t2) = JoinTaint(t2, t1)
SecretNeverDowngrades == JoinTaint("Clean", "Secret") = "Secret"
DerivedFromSecretNeverDowngrades == JoinTaint("Clean", "DerivedFromSecret") = "DerivedFromSecret"
\* Written without the ranks: a policy that refuses secrets reads only the mark.
FromSecret(t) == t \in {"Secret", "DerivedFromSecret"}
AllLatticeLaws ==
    /\ LatticeCommutative
    /\ LatticeAssociative
    /\ LatticeIdempotent
    /\ LatticeIdentity
    /\ SecretNeverDowngrades
    /\ DerivedFromSecretNeverDowngrades
AllPairs == TaintLevel \X TaintLevel
JoinTable == [a \in TaintLevel |-> [b \in TaintLevel |-> JoinTaint(a, b)]]
DiagonalCorrect == \A a \in TaintLevel : JoinTable[a][a] = a
SymmetricTable == \A a, b \in TaintLevel : JoinTable[a][b] = JoinTable[b][a]
BottomIsIdentity == \A a \in TaintLevel : JoinTable[a]["Clean"] = a

VARIABLES kind, taint1, taint2, itemTaint, controlTaint, phase, result, value, taintOut, effects,
          slot0, slot1, slot2, slotTaint0, slotTaint1, slotTaint2, written,
          pc, executed, states, durability
vars == <<kind, taint1, taint2, itemTaint, controlTaint, phase, result, value, taintOut, effects,
          slot0, slot1, slot2, slotTaint0, slotTaint1, slotTaint2, written,
          pc, executed, states, durability>>

Init ==
    /\ kind \in Operations
    /\ IF kind \in {"WriteEmpty", "WriteTaintEmpty", "WriteOutOfBounds", "WriteTaintOutOfBounds"}
         THEN taint1 = "Clean" ELSE taint1 \in TaintLevel
    /\ taint2 \in TaintLevel
    /\ IF kind \in AppendOperations THEN itemTaint \in TaintLevel ELSE itemTaint = "Clean"
    /\ IF kind \in AppendOperations THEN controlTaint \in TaintLevel ELSE controlTaint = "Clean"
    /\ phase = "Ready"
    /\ result = "None"
    /\ value = "None"
    /\ taintOut = "None"
    /\ effects = "None"
    /\ slot0 = CASE (kind = "Overwrite") \/ (kind = "UpdateTaint") -> "I64:1"
                [] kind = "ExprAdd" -> "I64:2"
                [] kind = "ExprAnd" -> "Bool:true"
                [] kind \in AppendOperations -> "List:0"
                [] OTHER -> "Empty"
    /\ slot1 = CASE kind = "ExprAdd" -> "I64:3"
                [] kind = "ExprAnd" -> "Bool:true"
                [] kind \in AppendOperations -> "I64:7"
                [] OTHER -> "Empty"
    /\ slot2 = IF kind \in AppendOperations
                THEN IF kind = "AppendIfTrue" THEN "Bool:true" ELSE "Bool:false"
                ELSE "Empty"
    /\ slotTaint0 = IF kind \in {"Overwrite", "UpdateTaint", "ExprAdd", "ExprAnd"} \cup AppendOperations
                     THEN taint1 ELSE "Clean"
    /\ slotTaint1 = IF kind \in {"ExprAdd", "ExprAnd"} \cup AppendOperations THEN taint2 ELSE "Clean"
    /\ slotTaint2 = IF kind \in AppendOperations THEN controlTaint ELSE "Clean"
    /\ written = IF kind \in AppendOperations THEN 3
                 ELSE IF kind \in {"ExprAdd", "ExprAnd"} THEN 2
                 ELSE IF kind \in {"Overwrite", "UpdateTaint"} THEN 1 ELSE 0
    /\ pc = 0
    /\ executed = 0
    /\ states = "Pending"
    /\ durability = "NotApplicable"

SlotValues == IF kind \in AppendOperations
              THEN slot0 \o "," \o slot1 \o "," \o slot2
              ELSE slot0 \o "," \o slot1
SlotTaints == IF kind \in AppendOperations
              THEN slotTaint0 \o "," \o slotTaint1 \o "," \o slotTaint2
              ELSE slotTaint0 \o "," \o slotTaint1
AppendValue(oldTaint, itemLevel, truth) ==
    "List:1[I64:1@" \o oldTaint
    \o (IF truth THEN ";I64:7@" \o itemLevel ELSE "")
    \o "];old[I64:1@" \o oldTaint \o "]"
Projection(k, t1, t2, it, ct, r, v, tout, eff, slots, slotTaints, count, pcValue, execValue, stepStates, durable) ==
    k \o "|" \o t1 \o "|" \o t2 \o "|" \o it \o "|" \o ct \o "|" \o r \o "|" \o v \o "|" \o tout
      \o "|" \o eff \o "|" \o slots \o "|" \o slotTaints \o "|" \o ToString(count)
      \o "|" \o ToString(pcValue) \o "|" \o ToString(execValue) \o "|" \o stepStates \o "|" \o durable

Advance(r, v, tout, eff, s0, s1, s2, st0, st1, st2, count) ==
    /\ phase = "Ready"
    /\ phase' = "Done"
    /\ result' = r
    /\ value' = v
    /\ taintOut' = tout
    /\ effects' = eff
    /\ slot0' = s0
    /\ slot1' = s1
    /\ slot2' = s2
    /\ slotTaint0' = st0
    /\ slotTaint1' = st1
    /\ slotTaint2' = st2
    /\ written' = count
    /\ UNCHANGED <<kind, taint1, taint2, itemTaint, controlTaint, pc, executed, states, durability>>
    /\ PrintT("VBROW:" \o Projection(kind', taint1', taint2', itemTaint', controlTaint', result', value', taintOut', effects',
                                      SlotValues', SlotTaints', written', pc', executed', states', durability'))

JoinStep ==
    /\ kind = "Join"
    /\ Advance("Value", "NA", JoinTaint(taint1, taint2), "None",
               slot0, slot1, slot2, slotTaint0, slotTaint1, slotTaint2, written)
ExprAddStep ==
    /\ kind = "ExprAdd"
    /\ Advance("Ok", "I64:5", JoinTaint(taint1, taint2), "None",
               slot0, slot1, slot2, slotTaint0, slotTaint1, slotTaint2, written)
ExprAndStep ==
    /\ kind = "ExprAnd"
    /\ Advance("Ok", "Bool:true", JoinTaint(taint1, taint2), "None",
               slot0, slot1, slot2, slotTaint0, slotTaint1, slotTaint2, written)
AppendIfStep ==
    /\ kind \in AppendOperations
    /\ Advance("Ok", AppendValue(itemTaint, taint2, kind = "AppendIfTrue"),
               JoinTaint(JoinTaint(taint1, taint2), controlTaint), "StoreList:1",
               slot0, slot1, slot2, slotTaint0, slotTaint1, slotTaint2, written)
WriteEmptyStep ==
    /\ kind = "WriteEmpty"
    /\ Advance("Ok", "NA", "NA", "WriteSlot:0:I64:7",
               "I64:7", slot1, slot2, taint2, slotTaint1, slotTaint2, 1)
OverwriteStep ==
    /\ kind = "Overwrite"
    /\ Advance("Ok", "NA", "NA", "WriteSlot:0:I64:7",
               "I64:7", slot1, slot2, taint2, slotTaint1, slotTaint2, written)
UpdateTaintStep ==
    /\ kind = "UpdateTaint"
    /\ Advance("Ok", "NA", "NA", "WriteTaint:0",
               slot0, slot1, slot2, taint2, slotTaint1, slotTaint2, written)
WriteTaintEmptyStep ==
    /\ kind = "WriteTaintEmpty"
    /\ Advance("SlotUninitialized:0", "NA", "NA", "None",
               "Empty", slot1, slot2, "Clean", slotTaint1, slotTaint2, 0)
WriteOutOfBoundsStep ==
    /\ kind = "WriteOutOfBounds"
    /\ Advance("SlotOutOfBounds:2", "NA", "NA", "None",
               "Empty", slot1, slot2, "Clean", slotTaint1, slotTaint2, 0)
WriteTaintOutOfBoundsStep ==
    /\ kind = "WriteTaintOutOfBounds"
    /\ Advance("SlotOutOfBounds:2", "NA", "NA", "None",
               "Empty", slot1, slot2, "Clean", slotTaint1, slotTaint2, 0)
DoneStep == /\ phase = "Done" /\ UNCHANGED vars
Next == JoinStep \/ ExprAddStep \/ ExprAndStep \/ AppendIfStep \/ WriteEmptyStep \/ OverwriteStep
        \/ UpdateTaintStep \/ WriteTaintEmptyStep \/ WriteOutOfBoundsStep \/ WriteTaintOutOfBoundsStep
        \/ DoneStep
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)

TypeOK ==
    /\ kind \in Operations
    /\ IF kind \in {"WriteEmpty", "WriteTaintEmpty", "WriteOutOfBounds", "WriteTaintOutOfBounds"}
         THEN taint1 = "Clean" ELSE taint1 \in TaintLevel
    /\ taint2 \in TaintLevel
    /\ itemTaint \in TaintLevel
    /\ controlTaint \in TaintLevel
    /\ phase \in {"Ready", "Done"}
    /\ result \in {"None", "Value", "Ok", "SlotUninitialized:0", "SlotOutOfBounds:2"}
    /\ value \in {"None", "NA", "I64:5", "Bool:true"}
         \cup {AppendValue(a, b, truth) : a \in TaintLevel, b \in TaintLevel, truth \in BOOLEAN}
    /\ taintOut \in TaintLevel \cup {"None", "NA"}
    /\ effects \in {"None", "StoreList:1", "WriteSlot:0:I64:7", "WriteTaint:0"}
    /\ slot0 \in {"Empty", "I64:1", "I64:2", "Bool:true", "List:0", "I64:7"}
    /\ slot1 \in {"Empty", "I64:3", "Bool:true", "I64:7"}
    /\ slot2 \in {"Empty", "Bool:true", "Bool:false"}
    /\ slotTaint0 \in TaintLevel
    /\ slotTaint1 \in TaintLevel
    /\ slotTaint2 \in TaintLevel
    /\ written \in 0..3
    /\ pc = 0
    /\ executed = 0
    /\ states = "Pending"
    /\ durability = "NotApplicable"
InitializedCount ==
    (IF slot0 = "Empty" THEN 0 ELSE 1)
    + (IF slot1 = "Empty" THEN 0 ELSE 1)
    + (IF slot2 = "Empty" THEN 0 ELSE 1)
ProjectionConsistent == written = InitializedCount
PairOutputDominatesInputs ==
    ((kind \in PairOperations) /\ (phase = "Done"))
      => (Rank(taintOut) >= Rank(taint1) /\ Rank(taintOut) >= Rank(taint2))
AppendOutputDominatesInputs ==
    ((kind \in AppendOperations) /\ (phase = "Done"))
      => (Rank(taintOut) >= Rank(taint1) /\ Rank(taintOut) >= Rank(taint2)
          /\ Rank(taintOut) >= Rank(controlTaint))
Inputs == IF kind \in AppendOperations THEN {taint1, taint2, controlTaint} ELSE {taint1, taint2}
SecretStaysSecret ==
    ((kind \in PairOperations \cup AppendOperations) /\ (phase = "Done"))
      => /\ ("Secret" \in Inputs) => (taintOut = "Secret")
         /\ (\E t \in Inputs : FromSecret(t)) <=> FromSecret(taintOut)
RefusalsAreReadOnly ==
    ((phase = "Done") /\ (result \in {"SlotUninitialized:0", "SlotOutOfBounds:2"}))
      => (effects = "None"
          /\ slot0 = (IF kind = "Overwrite" \/ kind = "UpdateTaint" THEN "I64:1" ELSE "Empty")
          /\ slot1 = (IF kind \in {"ExprAdd", "ExprAnd"} THEN
                       (IF kind = "ExprAdd" THEN "I64:3" ELSE "Bool:true") ELSE "Empty")
          /\ slotTaint0 = (IF kind \in {"Overwrite", "UpdateTaint"} THEN taint1 ELSE "Clean")
          /\ slotTaint1 = "Clean"
          /\ slot2 = "Empty"
          /\ slotTaint2 = "Clean"
          /\ written = (IF kind \in {"Overwrite", "UpdateTaint"} THEN 1 ELSE 0)
          /\ pc = 0
          /\ executed = 0
          /\ states = "Pending"
          /\ durability = "NotApplicable")
TemporalResult == /\ [] (phase = "Done" => result # "None")
                  /\ <> (phase = "Done")

THEOREM Spec => []LatticeCommutative
THEOREM Spec => []LatticeAssociative
THEOREM Spec => []LatticeIdempotent
THEOREM Spec => []LatticeIdentity
THEOREM Spec => []EvalExprTaintJoinCorrectness
THEOREM Spec => []SecretNeverDowngrades
THEOREM Spec => []DerivedFromSecretNeverDowngrades
THEOREM Spec => []DiagonalCorrect
THEOREM Spec => []SymmetricTable
THEOREM Spec => []BottomIsIdentity
====
