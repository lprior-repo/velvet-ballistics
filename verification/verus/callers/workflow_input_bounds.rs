const CALLS: [&str; 3] = ["input_bounds::accepts", "input_bounds::empty", "input_bounds::negative"];

#[path = "crates/vb_core/src/workflow/constraints.rs"]
mod constraints {
impl Bound {
    pub const fn contains(self, value: i64) -> bool {
        let (lower, upper) = self.endpoints();
        super::input_bounds::accepts(lower, upper, value)
    }
}
impl Bound {
    pub const fn inconsistency(self) -> bool {
        let (lower, upper) = self.endpoints();
        super::input_bounds::empty(lower, upper)
    }
}
}

#[path = "crates/vb_core/src/workflow/validate.rs"]
mod validate {
pub(super) fn validate_input_constraint(
    slot: SlotIdx,
    constraint: &CompiledInputConstraint,
) -> Result<(), WorkflowError> {
    let inconsistent =
        |issue: InputConstraintIssue| WorkflowError::InconsistentInputConstraint { slot, issue };
    if constraint.value_bound().inconsistency() {
        return Err(inconsistent(InputConstraintIssue::MinExceedsMax));
    }
    if constraint.length_bound().inconsistency() {
        return Err(inconsistent(
            InputConstraintIssue::MinLengthExceedsMaxLength,
        ));
    }
    if constraint
        .length_bound()
        .lower()
        .is_some_and(super::input_bounds::negative)
        || constraint
            .length_bound()
            .upper()
            .is_some_and(super::input_bounds::negative)
    {
        return Err(inconsistent(InputConstraintIssue::NegativeLengthBound));
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/input_constraints.rs"]
mod input_constraints {
fn validate_kind(kind: InputSlotKind, schema: &CompiledInputConstraint) -> Result<(), Issue> {
    if !super::schema_policy::applicable(
        schema.min.is_some() || schema.max.is_some(),
        matches!(kind, InputSlotKind::I64 | InputSlotKind::List),
    ) || !super::schema_policy::applicable(
        schema.min_length.is_some() || schema.max_length.is_some(),
        kind == InputSlotKind::Symbol,
    ) || !super::schema_policy::applicable(schema.element.is_some(), kind == InputSlotKind::List)
        || !super::schema_policy::applicable(
            schema.extra.as_option().is_some(),
            kind == InputSlotKind::Object,
        )
    {
        return Err(Issue::KeywordKindMismatch);
    }
    if kind == InputSlotKind::List
        && [schema.min, schema.max]
            .into_iter()
            .flatten()
            .any(super::input_bounds::negative)
    {
        return Err(Issue::NegativeLengthBound);
    }
    Ok(())
}
}
