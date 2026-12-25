---- MODULE GateAuthorization ----
(* Models vb_core manual_gate::authorize, the single authorization rule that
   evaluate_decision and verify_bound_receipt both apply. Every input combination
   is an initial state; the outcome is the kernel's first refusal in its fixed order.
   Evidence is required exactly when the gate is High risk and not compensatable,
   and separation applies when the gate is High risk or separation is Distinct. *)
EXTENDS Naturals, TLC, Sequences

Decisions == {"Approve", "Deny", "RequestMoreEvidence", "Delegate", "BreakGlass"}
Risks == {"Low", "Medium", "High"}
Separations == {"Disabled", "Distinct"}

VARIABLES decision, risk, separation, compensatable, requesterIsApprover,
          roleMatches, breakGlassAllowed, hasJustification, evidenceShown,
          hasReason, reasonRequired, outcome
vars == <<decision, risk, separation, compensatable, requesterIsApprover,
          roleMatches, breakGlassAllowed, hasJustification, evidenceShown,
          hasReason, reasonRequired, outcome>>

Kind == CASE decision = "Approve" -> "Approve"
             [] decision = "BreakGlass" -> "BreakGlass"
             [] OTHER -> "RoleOnly"

HighRisk == risk = "High"
SeparationApplies == HighRisk \/ separation = "Distinct"
EvidenceRequired == HighRisk /\ ~compensatable
SelfDecision == requesterIsApprover

ApproveOutcome ==
    IF ~roleMatches THEN "WrongRole"
    ELSE IF reasonRequired /\ ~hasReason THEN "ReasonRequired"
    ELSE IF EvidenceRequired /\ ~evidenceShown THEN "EvidenceNotShown"
    ELSE IF SeparationApplies /\ SelfDecision THEN "SeparationOfDutiesViolation"
    ELSE "Accept"

BreakGlassOutcome ==
    IF ~breakGlassAllowed THEN "BreakGlassNotAllowed"
    ELSE IF ~hasJustification THEN "BreakGlassJustificationRequired"
    ELSE IF SeparationApplies /\ SelfDecision THEN "SeparationOfDutiesViolation"
    ELSE IF EvidenceRequired /\ ~evidenceShown THEN "EvidenceNotShown"
    ELSE "Accept"

Authorize ==
    CASE Kind = "RoleOnly" -> IF roleMatches THEN "Accept" ELSE "WrongRole"
      [] Kind = "Approve" -> ApproveOutcome
      [] OTHER -> BreakGlassOutcome

Bit(b) == IF b THEN "1" ELSE "0"

TypeOK == /\ decision \in Decisions /\ risk \in Risks /\ separation \in Separations
          /\ compensatable \in BOOLEAN /\ requesterIsApprover \in BOOLEAN
          /\ roleMatches \in BOOLEAN /\ breakGlassAllowed \in BOOLEAN
          /\ hasJustification \in BOOLEAN /\ evidenceShown \in BOOLEAN
          /\ hasReason \in BOOLEAN /\ reasonRequired \in BOOLEAN
          /\ outcome \in {"Accept", "WrongRole", "ReasonRequired", "EvidenceNotShown",
                          "SeparationOfDutiesViolation", "BreakGlassNotAllowed",
                          "BreakGlassJustificationRequired"}

Init == /\ decision \in Decisions /\ risk \in Risks /\ separation \in Separations
        /\ compensatable \in BOOLEAN /\ requesterIsApprover \in BOOLEAN
        /\ roleMatches \in BOOLEAN /\ breakGlassAllowed \in BOOLEAN
        /\ hasJustification \in BOOLEAN /\ evidenceShown \in BOOLEAN
        /\ hasReason \in BOOLEAN /\ reasonRequired \in BOOLEAN
        /\ outcome = Authorize
        /\ PrintT("VBROW:" \o decision \o "|" \o risk \o "|" \o separation \o "|"
                  \o Bit(compensatable) \o Bit(requesterIsApprover) \o Bit(roleMatches) \o "|"
                  \o Bit(breakGlassAllowed) \o Bit(hasJustification) \o Bit(evidenceShown) \o "|"
                  \o Bit(hasReason) \o Bit(reasonRequired) \o "|" \o outcome)

Next == UNCHANGED vars
Spec == Init /\ [][Next]_vars

(* No approval or break-glass is accepted by the requester on their own
   request where separation applies. *)
NoSelfApproval == (outcome = "Accept" /\ Kind \in {"Approve", "BreakGlass"} /\ SeparationApplies)
                  => ~SelfDecision

(* What an accepted decision must have, listed per condition instead of in the
   order the kernel asks. *)
AcceptIsEarned ==
    outcome = "Accept" =>
        /\ decision # "BreakGlass" => roleMatches
        /\ decision = "BreakGlass" => breakGlassAllowed /\ hasJustification
        /\ (decision \in {"Approve", "BreakGlass"} /\ risk = "High" /\ ~compensatable)
              => evidenceShown
        /\ (decision = "Approve" /\ reasonRequired) => hasReason

(* A refusal names something that is really missing. *)
RefusalHasItsCause ==
    CASE outcome = "WrongRole" -> ~roleMatches /\ decision # "BreakGlass"
      [] outcome = "ReasonRequired" -> ~hasReason /\ decision = "Approve"
      [] outcome = "EvidenceNotShown" -> ~evidenceShown /\ risk = "High" /\ ~compensatable
      [] outcome = "SeparationOfDutiesViolation" ->
            requesterIsApprover /\ (risk = "High" \/ separation = "Distinct")
      [] outcome = "BreakGlassNotAllowed" -> ~breakGlassAllowed /\ decision = "BreakGlass"
      [] outcome = "BreakGlassJustificationRequired" -> ~hasJustification /\ decision = "BreakGlass"
      [] OTHER -> outcome = "Accept"
====
