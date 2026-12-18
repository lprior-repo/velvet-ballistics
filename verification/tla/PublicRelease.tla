---- MODULE PublicRelease ----
EXTENDS Naturals, TLC

Formats == {"match", "permissions", "content", "drop-exec", "add-exec", "missing"}
Histories == {"orphan", "rewritten", "tip-leak", "second-parent", "shallow",
              "graft", "replace", "missing-parent", "missing-blob"}
Moves == {"stable", "before", "after-zip", "after-tar"}
Cases == (Histories \X {"match"} \X {"match"} \X {"match"} \X {"match"} \X {"stable"})
      \cup ({"rewritten"} \X Formats \X Formats \X {"match"} \X {"match"} \X {"stable"})
      \cup ({"rewritten"} \X {"match"} \X {"match"} \X Formats \X Formats \X {"stable"})
      \cup ({"rewritten"} \X {"match"} \X {"match"} \X {"match"} \X {"match"} \X Moves)

History(c) == c[1]
MoveAt(c) == c[6]
Parents(c, n) ==
    IF n # 1 THEN {}
    ELSE CASE History(c) \in {"orphan", "tip-leak"} -> {}
           [] History(c) = "second-parent" -> {2, 3}
           [] OTHER -> {2}

Reachable(c) == {1} \cup Parents(c, 1)
Forbidden(c) == CASE History(c) = "tip-leak" -> {1}
                  [] History(c) = "second-parent" -> {3}
                  [] OTHER -> {}
Missing(c) == IF History(c) = "missing-parent" THEN {2} ELSE {}
Complete(c) == /\ Reachable(c) \cap Missing(c) = {}
               /\ History(c) # "missing-blob"
TrueView(c) == History(c) \notin {"shallow", "graft", "replace"}
PreflightOK(c) == /\ TrueView(c) /\ Complete(c)
                  /\ Reachable(c) \cap Forbidden(c) = {}

ArchiveOK(c, i) == c[i + 1] \in {"match", "permissions"}
Flag(b) == IF b THEN 1 ELSE 0
Mask(s) == Flag(1 \in s) + 2 * Flag(2 \in s) + 4 * Flag(3 \in s) + 8 * Flag(4 \in s)

VARIABLES input, pc, staged, tag, tagCreated, tried, verified
vars == <<input, pc, staged, tag, tagCreated, tried, verified>>

Init == /\ input \in Cases /\ pc = "preflight"
        /\ staged = FALSE /\ tag = "absent" /\ tagCreated = FALSE
        /\ tried = {} /\ verified = {}

Preflight ==
    /\ pc = "preflight"
    /\ pc' = IF PreflightOK(input) THEN "stage" ELSE "refused"
    /\ UNCHANGED <<input, staged, tag, tagCreated, tried, verified>>

Stage ==
    /\ pc = "stage" /\ staged' = TRUE /\ pc' = "sha-zip"
    /\ UNCHANGED <<input, tag, tagCreated, tried, verified>>

Archive(phase, i, next) ==
    /\ pc = phase
    /\ tried' = tried \cup {i}
    /\ IF ArchiveOK(input, i)
       THEN /\ verified' = verified \cup {i} /\ pc' = next
       ELSE /\ verified' = verified /\ pc' = "refused"
    /\ UNCHANGED <<input, staged, tag, tagCreated>>

CreateTag ==
    /\ pc = "create-tag" /\ tag' = "candidate" /\ tagCreated' = TRUE
    /\ pc' = "tag-initial"
    /\ UNCHANGED <<input, staged, tried, verified>>

MustMove == tag = "candidate" /\
    \/ /\ pc = "tag-initial" /\ MoveAt(input) = "before"
    \/ /\ pc = "tag-tar" /\ MoveAt(input) = "after-zip"
    \/ /\ pc = "tag-final" /\ MoveAt(input) = "after-tar"

MoveTag == /\ MustMove /\ tag' = "other"
           /\ UNCHANGED <<input, pc, staged, tagCreated, tried, verified>>

CheckTag(phase, next) ==
    /\ pc = phase
    /\ pc' = IF tag = "candidate" THEN next ELSE "refused"
    /\ UNCHANGED <<input, staged, tag, tagCreated, tried, verified>>

Operator == ~MustMove /\
    \/ Preflight \/ Stage
    \/ Archive("sha-zip", 1, "sha-tar")
    \/ Archive("sha-tar", 2, "create-tag")
    \/ CreateTag \/ CheckTag("tag-initial", "tag-zip")
    \/ Archive("tag-zip", 3, "tag-tar")
    \/ Archive("tag-tar", 4, "tag-final")
    \/ CheckTag("tag-final", "authorized")
    \/ /\ pc = "authorized" /\ pc' = "published"
       /\ UNCHANGED <<input, staged, tag, tagCreated, tried, verified>>

Terminal == pc \in {"published", "refused"}
Hold == Terminal /\ UNCHANGED vars
Next == Operator \/ MoveTag \/ Hold
Spec == Init /\ [][Next]_vars /\ WF_vars(Operator) /\ WF_vars(MoveTag)

TypeOK == /\ input \in Cases /\ staged \in BOOLEAN /\ tagCreated \in BOOLEAN
          /\ pc \in {"preflight", "stage", "sha-zip", "sha-tar", "create-tag",
                     "tag-initial", "tag-zip", "tag-tar", "tag-final",
                     "authorized", "published", "refused"}
          /\ tag \in {"absent", "candidate", "other"}
          /\ tried \subseteq 1..4 /\ verified \subseteq tried

SafeStaging == staged => PreflightOK(input)
SafeTag == tagCreated => staged /\ {1, 2} \subseteq verified
OrderedEvidence ==
    /\ \A i \in tried : 1..(i - 1) \subseteq verified
    /\ \A i \in verified : ArchiveOK(input, i)
    /\ (tried \cap {3, 4} # {}) => tagCreated
SafePublication == pc \in {"authorized", "published"} =>
    /\ tag = "candidate" /\ tagCreated /\ staged /\ verified = 1..4
    /\ MoveAt(input) = "stable"
StopsOnRefusal == [][pc = "refused" => UNCHANGED vars]_vars
Settles == <>Terminal
AuthorizedProgress == (PreflightOK(input) /\ MoveAt(input) = "stable" /\
                       \A i \in 1..4 : ArchiveOK(input, i)) => <>(pc = "published")

Emit == PrintT(<<"public-release-v1", input[1], input[2], input[3], input[4],
                 input[5], input[6], Flag(staged), Flag(tagCreated),
                 Flag(pc = "published"), Mask(tried), Mask(verified)>>)
Project == Terminal => Emit
====
