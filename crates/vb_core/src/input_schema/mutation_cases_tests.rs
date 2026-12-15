use super::defaults::apply_root_schema_defaults;
use super::materialize::intern;
use super::{
    CompiledInputField, InputDefaultValue, MAX_INPUT_SCHEMA_DEPTH, apply_input_schema_defaults,
    default_value, materialize_input_default,
};
use crate::value_store::ValueStoreCheckpointV1;
use crate::{
    CompiledInputConstraint, CompiledInputSlot, CoreError, InputSlotKind, ListId, ObjectField,
    ObjectId, Secretness, SlotIdx, SlotValue, SymbolId, Taint,
};

fn checkpoint() -> ValueStoreCheckpointV1 {
    ValueStoreCheckpointV1 {
        symbols: Vec::new(),
        lists: Vec::new(),
        list_taints: Vec::new(),
        objects: Vec::new(),
        blobs: Vec::new(),
        max_arena_entries: 0,
    }
}

fn field_with_default(name: &str, value: SlotValue) -> CompiledInputField {
    CompiledInputField {
        name: name.into(),
        kind: InputSlotKind::I64,
        constraint: CompiledInputConstraint {
            default_value: Some(value),
            ..CompiledInputConstraint::unconstrained()
        },
    }
}

fn object_constraint(fields: Box<[CompiledInputField]>) -> CompiledInputConstraint {
    CompiledInputConstraint {
        fields: Some(fields),
        ..CompiledInputConstraint::unconstrained()
    }
}

fn chain_checkpoint(levels: usize) -> Result<ValueStoreCheckpointV1, Box<dyn std::error::Error>> {
    let count = u32::try_from(levels)?;
    let mut cp = checkpoint();
    for level in 0..count {
        let value = match level.checked_add(1) {
            Some(next) if next < count => SlotValue::Object(ObjectId::new(next)),
            _ => SlotValue::I64(7),
        };
        cp.symbols.push(format!("f{level}").into_boxed_str());
        cp.objects
            .push(vec![ObjectField::clean(SymbolId::new(level), value)].into_boxed_slice());
    }
    Ok(cp)
}

fn deep_fields(level: usize, levels: usize) -> Box<[CompiledInputField]> {
    if level >= levels {
        return Box::new([]);
    }
    let next = match level.checked_add(1) {
        Some(next) => next,
        None => return Box::new([]),
    };
    let inner = CompiledInputConstraint {
        fields: Some(deep_fields(next, levels)),
        ..CompiledInputConstraint::unconstrained()
    };
    Box::new([CompiledInputField {
        name: format!("f{level}").into_boxed_str(),
        kind: InputSlotKind::Object,
        constraint: inner,
    }])
}

fn nested_default(levels: usize) -> InputDefaultValue {
    let mut value = InputDefaultValue::I64(7);
    for level in 0..levels {
        value = InputDefaultValue::Object(vec![(format!("f{level}").into_boxed_str(), value)]);
    }
    value
}

#[test]
fn default_value_selects_the_configured_source() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    let mut scalar = CompiledInputConstraint::unconstrained();
    scalar.default_value = Some(SlotValue::I64(3));
    check_assert_eq!(
        default_value(&scalar, &mut cp, Taint::Clean)?,
        Some(SlotValue::I64(3))
    );
    let none = CompiledInputConstraint::unconstrained();
    check_assert_eq!(default_value(&none, &mut cp, Taint::Clean)?, None);
    let mut both = CompiledInputConstraint::unconstrained();
    both.default_value = Some(SlotValue::I64(3));
    both.default_cold = Some(InputDefaultValue::I64(4));
    check_assert_eq!(
        default_value(&both, &mut cp, Taint::Clean),
        Err(CoreError::ResourceLimitExceeded {
            resource: "input schema defaults"
        })
    );
    let mut cold = CompiledInputConstraint::unconstrained();
    cold.default_cold = Some(InputDefaultValue::Text(Box::from("seed")));
    let materialized = default_value(&cold, &mut cp, Taint::Clean)?;
    check_assert_eq!(materialized, Some(SlotValue::Symbol(SymbolId::new(0))));
    let mut unsupported = CompiledInputConstraint::unconstrained();
    unsupported.default_value = Some(SlotValue::List(ListId::new(0)));
    check_assert_eq!(
        default_value(&unsupported, &mut cp, Taint::Clean),
        Err(CoreError::ResourceLimitExceeded {
            resource: "input schema defaults"
        })
    );
    Ok(())
}

#[test]
fn missing_fields_receive_their_defaults() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.objects.push(Vec::new().into_boxed_slice());
    let constraint = object_constraint(Box::new([field_with_default("g", SlotValue::I64(9))]));
    let taint = apply_input_schema_defaults(
        InputSlotKind::Object,
        &constraint,
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
        &mut cp,
    )?;
    check_assert_eq!(taint, Taint::Clean);
    let fields = cp
        .objects
        .first()
        .ok_or("missing cp.objects entry 0")?
        .as_ref();
    check_assert_eq!(fields.len(), 1);
    check_assert_eq!(
        fields.first().ok_or("missing fields entry 0")?.value,
        SlotValue::I64(9)
    );
    check_assert_eq!(
        fields.first().ok_or("missing fields entry 0")?.taint,
        Taint::Clean
    );
    let key = usize::try_from(fields.first().ok_or("missing fields entry 0")?.key.get())?;
    check_assert_eq!(cp.symbols.get(key).ok_or("missing symbol")?.as_ref(), "g");
    Ok(())
}

#[test]
fn secret_secretness_propagates_to_fields_and_root() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.symbols.push(Box::from("s"));
    cp.objects.push(
        vec![ObjectField::with_taint(
            SymbolId::new(0),
            SlotValue::I64(1),
            Taint::Clean,
        )]
        .into_boxed_slice(),
    );
    let field_constraint = CompiledInputConstraint {
        secretness: Secretness::Secret,
        ..CompiledInputConstraint::unconstrained()
    };
    let constraint = CompiledInputConstraint {
        fields: Some(Box::new([CompiledInputField {
            name: Box::from("s"),
            kind: InputSlotKind::I64,
            constraint: field_constraint,
        }])),
        ..CompiledInputConstraint::unconstrained()
    };
    let taint = apply_input_schema_defaults(
        InputSlotKind::Object,
        &constraint,
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
        &mut cp,
    )?;
    check_assert_eq!(taint, Taint::Secret);
    check_assert_eq!(
        cp.objects
            .first()
            .ok_or("missing cp.objects entry 0")?
            .first()
            .ok_or("missing cp.objects entry 0")?
            .taint,
        Taint::Secret
    );
    Ok(())
}

#[test]
fn root_defaults_route_to_the_declared_slot() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.symbols.push(Box::from("g"));
    cp.objects.push(Vec::new().into_boxed_slice());
    cp.objects.push(Vec::new().into_boxed_slice());
    let declarations = [CompiledInputSlot {
        slot: SlotIdx::new(1),
        kind: InputSlotKind::Object,
        constraint: object_constraint(Box::new([field_with_default("g", SlotValue::I64(7))])),
    }];
    let mut roots = [
        (
            SlotIdx::new(0),
            SlotValue::Object(ObjectId::new(0)),
            Taint::Clean,
        ),
        (
            SlotIdx::new(1),
            SlotValue::Object(ObjectId::new(1)),
            Taint::Clean,
        ),
    ];
    apply_root_schema_defaults(&mut roots, &declarations, &mut cp)?;
    check_assert_eq!(
        cp.objects
            .first()
            .ok_or("missing cp.objects entry 0")?
            .len(),
        0
    );
    check_assert_eq!(
        cp.objects.get(1).ok_or("missing cp.objects entry 1")?.len(),
        1
    );
    check_assert_eq!(
        cp.objects
            .get(1)
            .ok_or("missing cp.objects entry 1")?
            .first()
            .ok_or("missing cp.objects entry 0")?
            .value,
        SlotValue::I64(7)
    );
    Ok(())
}

#[test]
fn stable_roots_converge_immediately() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.objects.push(Vec::new().into_boxed_slice());
    let declarations = [CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind: InputSlotKind::Object,
        constraint: CompiledInputConstraint::unconstrained(),
    }];
    let mut roots = [(
        SlotIdx::new(0),
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
    )];
    apply_root_schema_defaults(&mut roots, &declarations, &mut cp)?;
    check_assert_eq!(
        cp.objects
            .first()
            .ok_or("missing cp.objects entry 0")?
            .len(),
        0
    );
    Ok(())
}

#[test]
fn defaults_depth_boundary_is_sixty_four() -> Result<(), Box<dyn std::error::Error>> {
    let deep = MAX_INPUT_SCHEMA_DEPTH
        .checked_add(1)
        .ok_or("depth boundary overflow")?;
    let mut ok_cp = chain_checkpoint(MAX_INPUT_SCHEMA_DEPTH)?;
    let ok_constraint = object_constraint(deep_fields(0, MAX_INPUT_SCHEMA_DEPTH));
    let taint = apply_input_schema_defaults(
        InputSlotKind::Object,
        &ok_constraint,
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
        &mut ok_cp,
    )?;
    check_assert_eq!(taint, Taint::Clean);
    let mut deep_cp = chain_checkpoint(deep)?;
    let deep_constraint = object_constraint(deep_fields(0, deep));
    let result = apply_input_schema_defaults(
        InputSlotKind::Object,
        &deep_constraint,
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
        &mut deep_cp,
    );
    check_assert_eq!(
        result,
        Err(CoreError::ResourceLimitExceeded {
            resource: "input schema defaults"
        })
    );
    Ok(())
}

#[test]
fn find_field_does_not_match_a_different_name() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.symbols.push(Box::from("b"));
    cp.symbols.push(Box::from("a"));
    cp.objects
        .push(vec![ObjectField::clean(SymbolId::new(0), SlotValue::I64(5))].into_boxed_slice());
    let constraint = object_constraint(Box::new([field_with_default("a", SlotValue::I64(7))]));
    let taint = apply_input_schema_defaults(
        InputSlotKind::Object,
        &constraint,
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
        &mut cp,
    )?;
    check_assert_eq!(taint, Taint::Clean);
    let fields = cp
        .objects
        .first()
        .ok_or("missing cp.objects entry 0")?
        .as_ref();
    check_assert_eq!(fields.len(), 2);
    let key = usize::try_from(fields.get(1).ok_or("missing fields entry 1")?.key.get())?;
    check_assert_eq!(cp.symbols.get(key).ok_or("missing symbol")?.as_ref(), "a");
    check_assert_eq!(
        fields.get(1).ok_or("missing fields entry 1")?.value,
        SlotValue::I64(7)
    );
    Ok(())
}

#[test]
fn payload_taint_folds_object_field_taints() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.symbols.push(Box::from("s"));
    cp.objects.push(
        vec![ObjectField::with_taint(
            SymbolId::new(0),
            SlotValue::I64(1),
            Taint::Secret,
        )]
        .into_boxed_slice(),
    );
    let taint = apply_input_schema_defaults(
        InputSlotKind::Object,
        &CompiledInputConstraint::unconstrained(),
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
        &mut cp,
    )?;
    check_assert_eq!(taint, Taint::Secret);
    Ok(())
}

#[test]
fn payload_taint_folds_list_taints() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    cp.lists.push(vec![SlotValue::I64(1)].into_boxed_slice());
    cp.list_taints.push(vec![Taint::Secret].into_boxed_slice());
    let taint = apply_input_schema_defaults(
        InputSlotKind::List,
        &CompiledInputConstraint::unconstrained(),
        SlotValue::List(ListId::new(0)),
        Taint::Clean,
        &mut cp,
    )?;
    check_assert_eq!(taint, Taint::Secret);
    Ok(())
}

#[test]
fn intern_reuses_existing_symbols() -> Result<(), Box<dyn std::error::Error>> {
    let mut cp = checkpoint();
    let first = intern(&mut cp, "alpha")?;
    let second = intern(&mut cp, "alpha")?;
    check_assert_eq!(first, second);
    check_assert_eq!(first, SymbolId::new(0));
    check_assert_eq!(cp.symbols.len(), 1);
    let other = intern(&mut cp, "beta")?;
    check_assert_eq!(other, SymbolId::new(1));
    check_assert_eq!(cp.symbols.len(), 2);
    Ok(())
}

#[test]
fn reserve_entry_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let mut fresh = checkpoint();
    let value = materialize_input_default(
        &InputDefaultValue::Text(Box::from("seed")),
        &mut fresh,
        Taint::Clean,
    )?;
    check_assert_eq!(value, SlotValue::Symbol(SymbolId::new(0)));
    let mut full = checkpoint();
    full.max_arena_entries = 5;
    full.symbols.push(Box::from("a"));
    full.symbols.push(Box::from("b"));
    full.symbols.push(Box::from("c"));
    full.symbols.push(Box::from("d"));
    full.symbols.push(Box::from("e"));
    let result = intern(&mut full, "f");
    check_assert_eq!(
        result,
        Err(CoreError::ResourceLimitExceeded {
            resource: "input defaults"
        })
    );
    let mut room = checkpoint();
    room.max_arena_entries = 5;
    for symbol in ["a", "b", "c", "d"] {
        room.symbols.push(Box::from(symbol));
    }
    check_assert_eq!(intern(&mut room, "f"), Ok(SymbolId::new(4)));
    Ok(())
}

fn list_chain(levels: usize) -> InputDefaultValue {
    (0..levels).fold(InputDefaultValue::I64(0), |inner, _| {
        InputDefaultValue::List(Box::new([inner]))
    })
}

#[test]
fn decode_depth_boundary_is_sixty_four() -> Result<(), Box<dyn std::error::Error>> {
    let deepest = list_chain(MAX_INPUT_SCHEMA_DEPTH);
    let bytes = postcard::to_allocvec(&deepest)?;
    check_assert_eq!(postcard::from_bytes::<InputDefaultValue>(&bytes)?, deepest);
    let over = MAX_INPUT_SCHEMA_DEPTH
        .checked_add(1)
        .ok_or("depth boundary overflow")?;
    let bytes = postcard::to_allocvec(&list_chain(over))?;
    check_condition!(postcard::from_bytes::<InputDefaultValue>(&bytes).is_err());
    Ok(())
}

#[test]
fn materialize_depth_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let deep = MAX_INPUT_SCHEMA_DEPTH
        .checked_add(1)
        .ok_or("depth boundary overflow")?;
    let mut cp = checkpoint();
    let ok = materialize_input_default(
        &nested_default(MAX_INPUT_SCHEMA_DEPTH),
        &mut cp,
        Taint::Clean,
    )?;
    check_condition!(matches!(ok, SlotValue::Object(_)));
    let mut deep_cp = checkpoint();
    let result = materialize_input_default(&nested_default(deep), &mut deep_cp, Taint::Clean);
    check_assert_eq!(
        result,
        Err(CoreError::ResourceLimitExceeded {
            resource: "input defaults"
        })
    );
    Ok(())
}

#[test]
fn materialize_visited_capacity_boundary() {
    let nested = |lists: usize, items: usize| {
        let inner =
            InputDefaultValue::List(vec![InputDefaultValue::I64(0); items].into_boxed_slice());
        InputDefaultValue::List(vec![inner; lists].into_boxed_slice())
    };
    let mut cp = checkpoint();
    let value = materialize_input_default(&nested(27, 37_036), &mut cp, Taint::Clean);
    assert_eq!(value, Ok(SlotValue::List(ListId::new(27))));
    let mut over = checkpoint();
    let result = materialize_input_default(&nested(16, 62_499), &mut over, Taint::Clean);
    assert_eq!(
        result,
        Err(CoreError::ResourceLimitExceeded {
            resource: "input defaults"
        })
    );
}
