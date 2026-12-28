const CALLS: [&str; 3] = ["schema_policy::omittable", "schema_policy::unambiguous", "schema_policy::applicable"];

#[path = "crates/vb_core/src/workflow/input_constraint.rs"]
mod input_constraint {
impl CompiledInputConstraint {
    pub const fn requires_value(&self) -> bool {
        !super::schema_policy::omittable(
            self.presence.is_required(),
            self.default_value.is_some(),
            self.default_cold.is_some(),
        )
    }
}
}

#[path = "crates/vb_core/src/workflow/input_constraints.rs"]
mod input_constraints {
pub(super) fn validate(
    parts: &WorkflowParts,
    slot: SlotIdx,
    kind: InputSlotKind,
    root: &CompiledInputConstraint,
) -> Result<(), Issue> {
    let mut pending = Vec::new();
    pending.try_reserve(1).map_err(|_| Issue::SchemaCapacity)?;
    pending.push((kind, root, 0usize));
    let mut visited = 0usize;
    while let Some((kind, schema, depth)) = pending.pop() {
        visited = visited.checked_add(1).ok_or(Issue::SchemaCapacity)?;
        if depth > MAX_INPUT_SCHEMA_DEPTH || visited > MAX_VALUES_PER_RUN {
            return Err(Issue::SchemaCapacity);
        }
        super::validate_input_constraint(slot, schema).map_err(|error| match error {
            super::WorkflowError::InconsistentInputConstraint { issue, .. } => issue,
            _ => Issue::SchemaCapacity,
        })?;
        validate_kind(kind, schema)?;
        if !super::schema_policy::unambiguous(
            schema.default_value.is_some(),
            schema.default_cold.is_some(),
        ) {
            return Err(Issue::ConflictingDefaults);
        }
        if let Some(fields) = schema.fields.as_deref() {
            if kind != InputSlotKind::Object {
                return Err(Issue::InvalidFieldSchema);
            }
            let next = depth.checked_add(1).ok_or(Issue::SchemaCapacity)?;
            if fields.len() > MAX_OBJECT_FIELDS_PER_VALUE {
                return Err(Issue::SchemaCapacity);
            }
            unique_names(
                fields.iter().map(|field| field.name.as_ref()),
                fields.len(),
                Issue::InvalidFieldSchema,
            )?;
            if pending
                .len()
                .checked_add(fields.len())
                .is_none_or(|count| count > MAX_VALUES_PER_RUN.saturating_sub(visited))
            {
                return Err(Issue::SchemaCapacity);
            }
            pending
                .try_reserve(fields.len())
                .map_err(|_| Issue::SchemaCapacity)?;
            for field in fields {
                if field.name.is_empty() {
                    return Err(Issue::InvalidFieldSchema);
                }
                pending.push((field.kind, &field.constraint, next));
            }
        }
        if let Some(value) = &schema.default_cold {
            validate_tree(value)?;
        }
    }
    validate_defaults(parts, slot, kind, root)
}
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
