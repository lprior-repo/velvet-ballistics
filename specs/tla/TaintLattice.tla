





















---- MODULE TaintLattice ----

EXTENDS Integers, FiniteSets, TLC




TaintLevel == {"Clean", "DerivedFromSecret", "Secret"}




Rank(t) ==
    CASE t = "Clean"              -> 0
      [] t = "DerivedFromSecret"  -> 1
      [] t = "Secret"            -> 2





join(a, b) ==
    LET ra == Rank(a)
        rb == Rank(b)
    IN  IF ra >= rb THEN a ELSE b




LatticeCommutative ==
    \A a \in TaintLevel, b \in TaintLevel :
        join(a, b) = join(b, a)




LatticeAssociative ==
    \A a \in TaintLevel, b \in TaintLevel, c \in TaintLevel :
        join(join(a, b), c) = join(a, join(b, c))




LatticeIdempotent ==
    \A a \in TaintLevel : join(a, a) = a




LatticeIdentity ==
    \A a \in TaintLevel : join(a, "Clean") = a




SecretNeverDowngrades ==
    join("Clean", "Secret") = "Secret"




DerivedFromSecretNeverDowngrades ==
    join("Clean", "DerivedFromSecret") = "DerivedFromSecret"





EvalExprTaintJoinCorrectness ==
    \A t1 \in TaintLevel, t2 \in TaintLevel :
        join(t1, t2) = join(t2, t1)  


AllLatticeLaws ==
    /\ LatticeCommutative
    /\ LatticeAssociative
    /\ LatticeIdempotent
    /\ LatticeIdentity
    /\ SecretNeverDowngrades
    /\ DerivedFromSecretNeverDowngrades


AllPairs == TaintLevel \X TaintLevel

JoinTable ==
    [ a \in TaintLevel |-> [ b \in TaintLevel |-> join(a, b) ] ]


DiagonalCorrect ==
    \A a \in TaintLevel : JoinTable[a][a] = a


SymmetricTable ==
    \A a \in TaintLevel, b \in TaintLevel : JoinTable[a][b] = JoinTable[b][a]


BottomIsIdentity ==
    \A a \in TaintLevel : JoinTable[a]["Clean"] = a


VARIABLE dummy

Init == dummy = 0
Next == dummy' = dummy
Spec == Init /\ [][Next]_dummy

THEOREM Spec => []LatticeCommutative
THEOREM Spec => []LatticeAssociative
THEOREM Spec => []LatticeIdempotent
THEOREM Spec => []LatticeIdentity
THEOREM Spec => []SecretNeverDowngrades
THEOREM Spec => []DerivedFromSecretNeverDowngrades
THEOREM Spec => []DiagonalCorrect
THEOREM Spec => []SymmetricTable
THEOREM Spec => []BottomIsIdentity

====
