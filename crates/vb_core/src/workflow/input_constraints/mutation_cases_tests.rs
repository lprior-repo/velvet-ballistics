use super::{validate, validate_kind, validate_tree};
use crate::ids::{SlotIdx, StepIdx, WorkflowDigest};
use crate::value::SlotValue;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputField, ExtraFields, InputConstraintIssue as Issue,
    InputDefaultValue, InputSlotKind, ResourceContract, WorkflowParts,
};

fn parts() -> WorkflowParts {
    WorkflowParts {
        name: "mutation-cases".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 0,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::new([]),
    }
}

fn validate_root(kind: InputSlotKind, root: &CompiledInputConstraint) -> Result<(), Issue> {
    validate(&parts(), SlotIdx::ZERO, kind, root)
}

fn field(
    name: &str,
    kind: InputSlotKind,
    constraint: CompiledInputConstraint,
) -> CompiledInputField {
    CompiledInputField {
        name: name.into(),
        kind,
        constraint,
    }
}

fn unconstrained() -> CompiledInputConstraint {
    CompiledInputConstraint::unconstrained()
}

fn num(min: Option<i64>, max: Option<i64>) -> CompiledInputConstraint {
    CompiledInputConstraint {
        min,
        max,
        ..unconstrained()
    }
}

fn lens(min: Option<i64>, max: Option<i64>) -> CompiledInputConstraint {
    CompiledInputConstraint {
        min_length: min,
        max_length: max,
        ..unconstrained()
    }
}

fn with_element(element: InputSlotKind) -> CompiledInputConstraint {
    CompiledInputConstraint {
        element: Some(element),
        ..unconstrained()
    }
}

fn with_extra(extra: ExtraFields) -> CompiledInputConstraint {
    CompiledInputConstraint {
        extra,
        ..unconstrained()
    }
}

fn object_with(fields: Box<[CompiledInputField]>) -> CompiledInputConstraint {
    CompiledInputConstraint {
        fields: Some(fields),
        ..unconstrained()
    }
}

fn scalar_fields(count: usize, prefix: &str) -> Box<[CompiledInputField]> {
    (0..count)
        .map(|index| {
            field(
                &format!("{prefix}{index}"),
                InputSlotKind::I64,
                unconstrained(),
            )
        })
        .collect()
}

fn monster_schema() -> CompiledInputConstraint {
    let children = (0..27).map(|index| {
        let constraint = CompiledInputConstraint {
            fields: Some(scalar_fields(37_036, "f")),
            ..unconstrained()
        };
        field(&format!("s{index}"), InputSlotKind::Object, constraint)
    });
    object_with(children.collect())
}

fn object_chain(depth: usize) -> CompiledInputConstraint {
    let mut constraint = unconstrained();
    for _ in 0..depth {
        let child = field("f", InputSlotKind::Object, constraint);
        constraint = object_with(Box::new([child]));
    }
    constraint
}

fn scalars(count: usize) -> Box<[InputDefaultValue]> {
    (0..count)
        .map(|_| InputDefaultValue::I64(0))
        .collect::<Vec<_>>()
        .into_boxed_slice()
}

fn monster_list() -> InputDefaultValue {
    let inner = (0..27).map(|_| InputDefaultValue::List(scalars(37_036)));
    InputDefaultValue::List(inner.collect::<Vec<_>>().into_boxed_slice())
}

fn monster_object() -> InputDefaultValue {
    let fields = (0..27).map(|index| {
        (
            format!("s{index}").into_boxed_str(),
            InputDefaultValue::List(scalars(37_036)),
        )
    });
    InputDefaultValue::Object(fields.collect())
}

fn object_default(count: usize) -> InputDefaultValue {
    let fields = (0..count).map(|index| {
        (
            format!("f{index}").into_boxed_str(),
            InputDefaultValue::I64(0),
        )
    });
    InputDefaultValue::Object(fields.collect())
}

fn list_chain(depth: usize) -> InputDefaultValue {
    let mut value = InputDefaultValue::I64(0);
    for _ in 0..depth {
        value = InputDefaultValue::List(Box::new([value]));
    }
    value
}

fn rejects(kind: InputSlotKind, constraint: CompiledInputConstraint) {
    assert_eq!(
        validate_kind(kind, &constraint),
        Err(Issue::KeywordKindMismatch)
    );
}

fn accepts(kind: InputSlotKind, constraint: CompiledInputConstraint) {
    assert_eq!(validate_kind(kind, &constraint), Ok(()));
}

#[test]
fn validate_accepts_unconstrained_and_consistent_slots() {
    assert_eq!(validate_root(InputSlotKind::I64, &unconstrained()), Ok(()));
    assert_eq!(
        validate_root(InputSlotKind::I64, &num(Some(0), Some(10))),
        Ok(())
    );
}

#[test]
fn validate_propagates_inconsistency_issues() {
    assert_eq!(
        validate_root(InputSlotKind::I64, &num(Some(5), Some(1))),
        Err(Issue::MinExceedsMax)
    );
    assert_eq!(
        validate_root(InputSlotKind::Symbol, &lens(Some(5), Some(1))),
        Err(Issue::MinLengthExceedsMaxLength)
    );
    assert_eq!(
        validate_root(InputSlotKind::Symbol, &lens(Some(-1), None)),
        Err(Issue::NegativeLengthBound)
    );
}

#[test]
fn validate_checks_hot_and_cold_defaults() {
    let conflict = CompiledInputConstraint {
        default_value: Some(SlotValue::I64(1)),
        default_cold: Some(InputDefaultValue::I64(1)),
        ..unconstrained()
    };
    assert_eq!(
        validate_root(InputSlotKind::I64, &conflict),
        Err(Issue::ConflictingDefaults)
    );
    let hot_valid = CompiledInputConstraint {
        default_value: Some(SlotValue::I64(5)),
        ..unconstrained()
    };
    assert_eq!(validate_root(InputSlotKind::I64, &hot_valid), Ok(()));
    let cold_valid = CompiledInputConstraint {
        default_cold: Some(InputDefaultValue::I64(5)),
        ..unconstrained()
    };
    assert_eq!(validate_root(InputSlotKind::I64, &cold_valid), Ok(()));
    let hot_invalid = CompiledInputConstraint {
        min: Some(10),
        default_value: Some(SlotValue::I64(5)),
        ..unconstrained()
    };
    assert_eq!(
        validate_root(InputSlotKind::I64, &hot_invalid),
        Err(Issue::InvalidDefault)
    );
    let cold_invalid = CompiledInputConstraint {
        min: Some(10),
        default_cold: Some(InputDefaultValue::I64(5)),
        ..unconstrained()
    };
    assert_eq!(
        validate_root(InputSlotKind::I64, &cold_invalid),
        Err(Issue::InvalidDefault)
    );
}

#[test]
fn validate_enforces_field_schema_rules() {
    assert_eq!(
        validate_root(
            InputSlotKind::I64,
            &object_with(Box::new([field("f", InputSlotKind::I64, unconstrained())]))
        ),
        Err(Issue::InvalidFieldSchema)
    );
    assert_eq!(
        validate_root(
            InputSlotKind::Object,
            &object_with(Box::new([
                field("a", InputSlotKind::I64, unconstrained()),
                field("b", InputSlotKind::I64, unconstrained())
            ]))
        ),
        Ok(())
    );
    assert_eq!(
        validate_root(
            InputSlotKind::Object,
            &object_with(Box::new([
                field("a", InputSlotKind::I64, unconstrained()),
                field("a", InputSlotKind::I64, unconstrained())
            ]))
        ),
        Err(Issue::InvalidFieldSchema)
    );
    assert_eq!(
        validate_root(
            InputSlotKind::Object,
            &object_with(Box::new([field("", InputSlotKind::I64, unconstrained())]))
        ),
        Err(Issue::InvalidFieldSchema)
    );
}

#[test]
fn validate_enforces_object_field_count_boundary() {
    assert_eq!(
        validate_root(
            InputSlotKind::Object,
            &object_with(scalar_fields(65_535, "f"))
        ),
        Ok(())
    );
    assert_eq!(
        validate_root(
            InputSlotKind::Object,
            &object_with(scalar_fields(65_536, "f"))
        ),
        Err(Issue::SchemaCapacity)
    );
}

#[test]
fn validate_enforces_schema_depth_boundary() {
    assert_eq!(
        validate_root(InputSlotKind::Object, &object_chain(64)),
        Ok(())
    );
    assert_eq!(
        validate_root(InputSlotKind::Object, &object_chain(65)),
        Err(Issue::SchemaCapacity)
    );
}

#[test]
fn validate_enforces_schema_value_budget() {
    assert_eq!(
        validate_root(InputSlotKind::Object, &monster_schema()),
        Ok(())
    );
}

#[test]
fn validate_kind_rejects_mismatched_keywords() {
    rejects(InputSlotKind::Bool, num(Some(0), None));
    rejects(InputSlotKind::Bool, num(None, Some(0)));
    rejects(InputSlotKind::Bool, lens(Some(0), None));
    rejects(InputSlotKind::I64, lens(Some(0), None));
    rejects(InputSlotKind::I64, lens(None, Some(0)));
    rejects(InputSlotKind::I64, with_element(InputSlotKind::I64));
    rejects(InputSlotKind::Symbol, with_element(InputSlotKind::I64));
    rejects(InputSlotKind::I64, with_extra(ExtraFields::Allow));
    rejects(
        InputSlotKind::I64,
        CompiledInputConstraint {
            min_length: Some(0),
            element: Some(InputSlotKind::I64),
            ..unconstrained()
        },
    );
    rejects(
        InputSlotKind::I64,
        CompiledInputConstraint {
            element: Some(InputSlotKind::I64),
            extra: ExtraFields::Allow,
            ..unconstrained()
        },
    );
}

#[test]
fn validate_kind_accepts_matching_keywords() {
    accepts(InputSlotKind::I64, num(Some(0), Some(10)));
    accepts(InputSlotKind::Symbol, lens(Some(0), Some(5)));
    accepts(
        InputSlotKind::List,
        CompiledInputConstraint {
            element: Some(InputSlotKind::I64),
            min: Some(0),
            max: Some(5),
            ..unconstrained()
        },
    );
    accepts(InputSlotKind::Object, with_extra(ExtraFields::Reject));
}

#[test]
fn validate_kind_rejects_negative_list_bounds() {
    accepts(InputSlotKind::List, num(Some(0), Some(5)));
    accepts(InputSlotKind::List, num(None, Some(0)));
    assert_eq!(
        validate_kind(InputSlotKind::List, &num(Some(-1), None)),
        Err(Issue::NegativeLengthBound)
    );
}

#[test]
fn validate_tree_enforces_collection_size_bounds() {
    assert_eq!(
        validate_tree(&InputDefaultValue::List(scalars(65_535))),
        Ok(())
    );
    assert_eq!(
        validate_tree(&InputDefaultValue::List(scalars(65_536))),
        Err(Issue::SchemaCapacity)
    );
    assert_eq!(validate_tree(&object_default(65_535)), Ok(()));
    assert_eq!(
        validate_tree(&object_default(65_536)),
        Err(Issue::SchemaCapacity)
    );
}

#[test]
fn validate_tree_enforces_unique_object_keys() {
    let duplicate = InputDefaultValue::Object(vec![
        ("k".into(), InputDefaultValue::I64(0)),
        ("k".into(), InputDefaultValue::I64(1)),
    ]);
    assert_eq!(validate_tree(&duplicate), Err(Issue::InvalidDefault));
    let unique = InputDefaultValue::Object(vec![
        ("a".into(), InputDefaultValue::I64(0)),
        ("b".into(), InputDefaultValue::I64(1)),
    ]);
    assert_eq!(validate_tree(&unique), Ok(()));
}

#[test]
fn validate_tree_enforces_nested_object_traversal() {
    let inner = InputDefaultValue::Object(vec![
        ("k".into(), InputDefaultValue::I64(0)),
        ("k".into(), InputDefaultValue::I64(1)),
    ]);
    let outer = InputDefaultValue::Object(vec![("o".into(), inner)]);
    assert_eq!(validate_tree(&outer), Err(Issue::InvalidDefault));
}

#[test]
fn validate_tree_enforces_depth_boundary() {
    assert_eq!(validate_tree(&list_chain(64)), Ok(()));
    assert_eq!(validate_tree(&list_chain(65)), Err(Issue::SchemaCapacity));
}

#[test]
fn validate_tree_enforces_value_budget() {
    assert_eq!(validate_tree(&monster_list()), Ok(()));
    assert_eq!(validate_tree(&monster_object()), Ok(()));
}
