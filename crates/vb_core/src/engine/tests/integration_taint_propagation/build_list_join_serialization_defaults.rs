#[test]
fn build_list_with_taint_returns_random_when_any_item_is_random() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Random)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(0), SlotIdx::new(1)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Random)
}

#[test]
fn build_list_with_taint_returns_time_dependent_when_any_item_time_dependent() -> Result<(), String>
{
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Random)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::TimeDependent)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(0), SlotIdx::new(1)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::TimeDependent)
}

#[test]
fn build_list_with_taint_all_five_variants_returns_secret() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 5).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(3), Taint::Secret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(3), SlotValue::I64(4), Taint::Random)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(4), SlotValue::I64(5), Taint::TimeDependent)
        .map_err(|e| e.to_string())?;

    let items = vec![
        SlotIdx::new(0),
        SlotIdx::new(1),
        SlotIdx::new(2),
        SlotIdx::new(3),
        SlotIdx::new(4),
    ];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn build_list_with_taint_stores_per_item_random_taint_in_value_store() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(42), Taint::Random)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::ZERO];

    use crate::engine::object_list::build_list_with_taint;
    let (list, _) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    let (_, item_taint) = store
        .list_item_with_taint(list, 0)
        .map_err(|e| e.to_string())?;
    ensure_equal(item_taint, Taint::Random)
}

#[test]
fn join_taint_full_625_quadruples_respect_lattice() {
    let all = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for a in all {
        for b in all {
            for c in all {
                for d in all {
                    let left = join_taint(join_taint(a, b), join_taint(c, d));
                    let right = join_taint(join_taint(c, d), join_taint(a, b));
                    assert_eq!(left, right);
                }
            }
        }
    }
}

#[test]
fn join_taint_is_associative_for_all_125_triples() {
    let all = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for a in all {
        for b in all {
            for c in all {
                let ab_c = join_taint(join_taint(a, b), c);
                let a_bc = join_taint(a, join_taint(b, c));
                assert_eq!(ab_c, a_bc, "associativity failed for ({a:?}, {b:?}, {c:?})");
            }
        }
    }
}

#[test]
fn join_taint_chain_matches_pairwise_max() {
    let all = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for a in all {
        for b in all {
            for c in all {
                let chain = join_taint(join_taint(a, b), c);
                let pair_max = join_taint(a, join_taint(b, c));
                assert_eq!(chain, pair_max);

                let disc_chain = match chain {
                    Taint::Clean => 0,
                    Taint::Random => 1,
                    Taint::TimeDependent => 2,
                    Taint::DerivedFromSecret => 3,
                    Taint::Secret => 4,
                };
                let disc_a = match a {
                    Taint::Clean => 0,
                    Taint::Random => 1,
                    Taint::TimeDependent => 2,
                    Taint::DerivedFromSecret => 3,
                    Taint::Secret => 4,
                };
                let disc_b = match b {
                    Taint::Clean => 0,
                    Taint::Random => 1,
                    Taint::TimeDependent => 2,
                    Taint::DerivedFromSecret => 3,
                    Taint::Secret => 4,
                };
                let disc_c = match c {
                    Taint::Clean => 0,
                    Taint::Random => 1,
                    Taint::TimeDependent => 2,
                    Taint::DerivedFromSecret => 3,
                    Taint::Secret => 4,
                };
                assert!(disc_chain >= disc_a);
                assert!(disc_chain >= disc_b);
                assert!(disc_chain >= disc_c);
            }
        }
    }
}

#[test]
fn taint_postcard_roundtrip_preserves_all_five_variants() {
    let variants = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for variant in variants {
        let bytes = postcard::to_allocvec(&variant);
        assert!(
            bytes.is_ok(),
            "postcard serialization should succeed for {variant:?}"
        );
        let Ok(bytes) = bytes else {
            continue;
        };
        let recovered: Result<Taint, _> = postcard::from_bytes(&bytes);
        assert!(
            recovered.is_ok(),
            "postcard deserialization should succeed for {variant:?}"
        );
        let Ok(recovered) = recovered else {
            continue;
        };
        assert_eq!(
            variant, recovered,
            "postcard roundtrip must preserve {variant:?}"
        );
    }
}

#[test]
fn postcard_roundtrip_preserves_join_taint_result() {
    let all = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for a in all {
        let joined = join_taint(a, Taint::TimeDependent);
        let bytes = postcard::to_allocvec(&joined);
        assert!(bytes.is_ok());
        let Ok(bytes) = bytes else {
            continue;
        };
        let recovered: Result<Taint, _> = postcard::from_bytes(&bytes);
        assert!(recovered.is_ok());
        let Ok(recovered) = recovered else {
            continue;
        };
        let expected = match a {
            Taint::Secret => Taint::Secret,
            Taint::DerivedFromSecret => Taint::DerivedFromSecret,
            Taint::Clean | Taint::Random | Taint::TimeDependent => Taint::TimeDependent,
        };
        assert_eq!(recovered, expected);
    }
}

#[test]
fn postcard_encoding_distinguishes_all_five_variants() -> Result<(), Box<dyn std::error::Error>> {
    let all = [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ];
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            if i != j {
                check_assert_ne!(a, b);
                let bytes_a = postcard::to_allocvec(a)?;
                let bytes_b = postcard::to_allocvec(b)?;
                check_assert_ne!(
                    bytes_a,
                    bytes_b,
                    "postcard encoding must distinguish {a:?} from {b:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn postcard_deserializes_unknown_taint_discriminant_to_valid_taint() {
    for disc in 0u8..=255u8 {
        let expected = [
            Taint::Clean,
            Taint::DerivedFromSecret,
            Taint::Secret,
            Taint::Random,
            Taint::TimeDependent,
        ];
        assert_eq!(
            postcard::from_bytes::<Taint>(&[disc]).ok(),
            expected.get(usize::from(disc)).copied()
        );
    }
}

#[test]
fn new_runframe_initializes_all_taint_to_clean() -> Result<(), String> {
    let run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 4).map_err(|e| e.to_string())?;

    for i in 0..4 {
        let slot = SlotIdx::new(i);
        match run.read_taint(slot) {
            Err(EngineError::SlotUninitialized { slot: s }) if s == slot => {}
            other => {
                return Err(format!("taint {i} should be uninitialized, got: {other:?}"));
            }
        }
    }

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 4).map_err(|e| e.to_string())?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
        .map_err(|e| e.to_string())?;
    let taint = run.read_taint(SlotIdx::new(0)).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Clean)
}

#[test]
fn taint_snapshot_defaults_to_clean_for_write_slot() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2).map_err(|e| e.to_string())?;

    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(99), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let snapshot = run.taint_snapshot();
    check_assert_eq!(snapshot.len(), 2);
    check_assert_eq!(snapshot.first().copied(), Some(Taint::Clean));
    check_assert_eq!(snapshot.get(1).copied(), Some(Taint::Secret));
    Ok(())
}

#[test]
fn initialized_slots_includes_taint_for_all_five_variants() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 5).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(3), Taint::Secret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(3), SlotValue::I64(4), Taint::Random)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(4), SlotValue::I64(5), Taint::TimeDependent)
        .map_err(|e| e.to_string())?;

    let initialized = run.initialized_slots().map_err(|e| e.to_string())?;
    check_assert_eq!(initialized.len(), 5);

    let mut seen = [false; 5];
    for (_, _, taint) in &initialized {
        match taint {
            Taint::Clean => seen[0] = true,
            Taint::DerivedFromSecret => seen[1] = true,
            Taint::Secret => seen[2] = true,
            Taint::Random => seen[3] = true,
            Taint::TimeDependent => seen[4] = true,
        }
    }
    check_condition!(
        seen.iter().all(|s| *s),
        "all five taint variants must appear"
    );
    Ok(())
}
