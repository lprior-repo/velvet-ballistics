use crate::mod_compile_lowering::{canonical_primitive_name, digest_step_primitive};
use crate::{ScalarValue, StepPrimitive};
use blake3::Hasher;
use proptest::prelude::*;

#[cfg(test)]
fn try_digest_step(
    primitive: &StepPrimitive,
) -> Result<blake3::Hash, crate::mod_compile_errors::CompileErrors> {
    let mut hasher = Hasher::new();
    digest_step_primitive(&mut hasher, primitive)?;
    Ok(hasher.finalize())
}

#[test]
fn digest_step_wait_includes_wait_label_when_wait_primitive_is_hashed()
-> Result<(), Box<dyn std::error::Error>> {
    let wait = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("30".into()),
    };

    let digest_wait = try_digest_step(&wait)?;

    let mut hasher_catch_all = Hasher::new();
    hasher_catch_all.update(b"wait");
    let digest_catch_all = hasher_catch_all.finalize();

    check_assert_ne!(
        digest_wait,
        digest_catch_all,
        "Wait arm must hash field bytes beyond just the primitive name 'wait'; \
         pre-fix catch-all hash checked only the name"
    );
    Ok(())
}

#[test]
fn event_field_affects_hasher_state_when_event_values_differ()
-> Result<(), Box<dyn std::error::Error>> {
    let wait_a = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("30".into()),
    };
    let wait_b = StepPrimitive::Wait {
        event: Some("1".into()),
        timeout: Some("30".into()),
    };

    let digest_a = try_digest_step(&wait_a)?;

    let digest_b = try_digest_step(&wait_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "Wait primitives with different event values must produce different hasher states"
    );
    Ok(())
}

#[test]
fn timeout_field_affects_hasher_state_when_timeout_values_differ()
-> Result<(), Box<dyn std::error::Error>> {
    let wait_a = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("10".into()),
    };
    let wait_b = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("20".into()),
    };

    let digest_a = try_digest_step(&wait_a)?;

    let digest_b = try_digest_step(&wait_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "Wait primitives with different timeout values must produce different hasher states"
    );
    Ok(())
}

#[test]
fn none_event_uses_none_sentinel_when_event_is_absent() -> Result<(), Box<dyn std::error::Error>> {
    let wait_until = StepPrimitive::Wait {
        event: None,
        timeout: Some("30".into()),
    };
    let wait_event_probe = StepPrimitive::Wait {
        event: Some("none_sentinel_probe".into()),
        timeout: Some("30".into()),
    };

    let digest_until = try_digest_step(&wait_until)?;

    let digest_probe = try_digest_step(&wait_event_probe)?;

    check_assert_ne!(
        digest_until,
        digest_probe,
        "event=None must produce a different digest than \
         event=Some(\"none_sentinel_probe\"); sentinel b\"none\" must be unambiguous"
    );
    Ok(())
}

#[test]
fn none_timeout_uses_none_sentinel_when_timeout_is_absent() -> Result<(), Box<dyn std::error::Error>>
{
    let wait_unbounded = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: None,
    };
    let wait_probe = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("none_sentinel_probe".into()),
    };

    let digest_unbounded = try_digest_step(&wait_unbounded)?;

    let digest_probe = try_digest_step(&wait_probe)?;

    check_assert_ne!(
        digest_unbounded,
        digest_probe,
        "timeout=None must produce a different digest than \
         timeout=Some(\"none_sentinel_probe\"); sentinel b\"none\" must be unambiguous"
    );
    Ok(())
}

#[test]
fn digest_step_wait_arm_is_deterministic_when_same_input_hashed_twice()
-> Result<(), Box<dyn std::error::Error>> {
    let wait = StepPrimitive::Wait {
        event: Some("42".into()),
        timeout: Some("99".into()),
    };

    let digest1 = try_digest_step(&wait)?;

    let digest2 = try_digest_step(&wait)?;

    check_assert_eq!(
        digest1,
        digest2,
        "Same Wait primitive hashed twice must produce identical digests"
    );
    Ok(())
}

#[test]
fn digest_step_wait_vs_catch_all_never_collides_when_explicit_arm_is_active()
-> Result<(), Box<dyn std::error::Error>> {
    let wait = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("5".into()),
    };

    let digest_explicit = try_digest_step(&wait)?;

    let mut hasher_catch_all = Hasher::new();
    hasher_catch_all.update(b"wait");
    let digest_catch_all = hasher_catch_all.finalize();

    check_assert_ne!(
        digest_explicit,
        digest_catch_all,
        "Explicit Wait arm must produce a different hash than the pre-fix catch-all \
         which only hashed the primitive name b\"wait\""
    );
    Ok(())
}

#[test]
fn digest_step_wait_no_panic_for_three_legal_shapes_when_any_wait_configuration_used()
-> Result<(), Box<dyn std::error::Error>> {
    let shapes: [StepPrimitive; 3] = [
        StepPrimitive::Wait {
            event: None,
            timeout: Some("5".into()),
        },
        StepPrimitive::Wait {
            event: Some("0".into()),
            timeout: None,
        },
        StepPrimitive::Wait {
            event: Some("0".into()),
            timeout: Some("30".into()),
        },
    ];

    for shape in &shapes {
        let digest = try_digest_step(shape)?;
        check_condition!(
            !digest.as_bytes().iter().all(|b| *b == 0),
            "digest_step_primitive must produce non-zero hash output for legal Wait shape"
        );
    }
    Ok(())
}

#[test]
fn wait_until_hashes_label_sentinel_and_timeout_when_event_is_absent()
-> Result<(), Box<dyn std::error::Error>> {
    let until_a = StepPrimitive::Wait {
        event: None,
        timeout: Some("5".into()),
    };
    let until_b = StepPrimitive::Wait {
        event: None,
        timeout: Some("10".into()),
    };

    let digest_a = try_digest_step(&until_a)?;

    let digest_b = try_digest_step(&until_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "WaitUntil with different timeouts must produce different digests; \
         timeout field must be included in hasher state"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_discriminates_wait_until_from_wait_event_when_event_position_differs()
-> Result<(), Box<dyn std::error::Error>> {
    let wait_until = StepPrimitive::Wait {
        event: None,
        timeout: Some("5".into()),
    };
    let wait_event = StepPrimitive::Wait {
        event: Some("5".into()),
        timeout: None,
    };

    let digest_until = try_digest_step(&wait_until)?;

    let digest_event = try_digest_step(&wait_event)?;

    check_assert_ne!(
        digest_until,
        digest_event,
        "digest_step_primitive must discriminate WaitUntil from WaitEvent via \
         positional b\"none\" sentinel (DD-4); WaitUntil hashes \
         b\"wait\"+b\"none\"+timeout while WaitEvent hashes \
         b\"wait\"+event+b\"none\""
    );
    Ok(())
}

#[test]
fn digest_step_primitive_uses_exact_b_none_sentinel_when_event_is_absent()
-> Result<(), Box<dyn std::error::Error>> {
    let wait_until = StepPrimitive::Wait {
        event: None,
        timeout: Some("30".into()),
    };

    let digest_until = try_digest_step(&wait_until)?;

    let mut hasher_ref = Hasher::new();
    hasher_ref.update(b"wait");
    hasher_ref.update(b"event:");
    hasher_ref.update(&[0x11]);
    hasher_ref.update(b"timeout:");
    hasher_ref.update(&[0x10]);
    let timeout_bytes = b"30";
    let len = u32::try_from(timeout_bytes.len())
        .unwrap_or(u32::MAX)
        .to_le_bytes();
    hasher_ref.update(&[0x01]);
    hasher_ref.update(&len);
    hasher_ref.update(timeout_bytes);
    let digest_ref = hasher_ref.finalize();

    check_assert_eq!(
        digest_until,
        digest_ref,
        "WaitUntil (event=None) must use TAG_NONE sentinel with length-prefixed timeout"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_uses_exact_b_none_sentinel_when_timeout_is_absent()
-> Result<(), Box<dyn std::error::Error>> {
    let wait_unbounded = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: None,
    };

    let digest_unbounded = try_digest_step(&wait_unbounded)?;

    let mut hasher_ref = Hasher::new();
    hasher_ref.update(b"wait");
    hasher_ref.update(b"event:");
    hasher_ref.update(&[0x10]);
    let event_bytes = b"0";
    let event_len = u32::try_from(event_bytes.len())
        .unwrap_or(u32::MAX)
        .to_le_bytes();
    hasher_ref.update(&[0x01]);
    hasher_ref.update(&event_len);
    hasher_ref.update(event_bytes);
    hasher_ref.update(b"timeout:");
    hasher_ref.update(&[0x11]);
    let digest_ref = hasher_ref.finalize();

    check_assert_eq!(
        digest_unbounded,
        digest_ref,
        "WaitEvent unbounded (timeout=None) must use TAG_NONE sentinel with tagged event"
    );
    Ok(())
}

#[test]
fn canonical_primitive_name_returns_wait_when_primitive_is_wait()
-> Result<(), Box<dyn std::error::Error>> {
    let wait_until = StepPrimitive::Wait {
        event: None,
        timeout: Some("5".into()),
    };
    let wait_event_unbounded = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: None,
    };
    let wait_event_bounded = StepPrimitive::Wait {
        event: Some("0".into()),
        timeout: Some("30".into()),
    };

    check_assert_eq!(
        canonical_primitive_name(&wait_until)?,
        "wait",
        "canonical_primitive_name must return 'wait' for WaitUntil"
    );
    check_assert_eq!(
        canonical_primitive_name(&wait_event_unbounded)?,
        "wait",
        "canonical_primitive_name must return 'wait' for WaitEvent unbounded"
    );
    check_assert_eq!(
        canonical_primitive_name(&wait_event_bounded)?,
        "wait",
        "canonical_primitive_name must return 'wait' for WaitEvent bounded"
    );
    Ok(())
}

#[test]
fn canonical_primitive_name_returns_non_empty_distinct_name_for_every_variant()
-> Result<(), Box<dyn std::error::Error>> {
    let variants: [(&str, StepPrimitive); 12] = [
        (
            "set",
            StepPrimitive::Set {
                output: "x".into(),
                value: "0".into(),
            },
        ),
        (
            "save",
            StepPrimitive::Save {
                value: ScalarValue::Integer(0),
            },
        ),
        (
            "do",
            StepPrimitive::Do {
                action: "act".into(),
                input: "0".into(),
            },
        ),
        (
            "choose",
            StepPrimitive::Choose {
                branches: vec![],
                otherwise: None,
            },
        ),
        (
            "for_each",
            StepPrimitive::ForEach {
                variable: "item".into(),
                input: "0".into(),
                at_once: None,
                body: vec![],
            },
        ),
        ("together", StepPrimitive::Together { branches: vec![] }),
        (
            "collect",
            StepPrimitive::Collect {
                variable: "page".into(),
                source: "0".into(),
                pages: None,
                items: None,
                body: vec![],
            },
        ),
        (
            "reduce",
            StepPrimitive::Aggregate {
                variable: "acc".into(),
                input: "0".into(),
                each: None,
                initial: "0".into(),
                body: vec![],
            },
        ),
        (
            "repeat",
            StepPrimitive::Repeat {
                max_attempts: 3,
                body: vec![],
            },
        ),
        (
            "wait",
            StepPrimitive::Wait {
                event: None,
                timeout: Some("5".into()),
            },
        ),
        (
            "ask",
            StepPrimitive::Ask {
                prompt: "go?".into(),
                timeout: None,
            },
        ),
        (
            "finish",
            StepPrimitive::Finish {
                result: ScalarValue::Integer(0),
            },
        ),
    ];

    let mut seen_names: Vec<&str> = Vec::with_capacity(variants.len());

    for (expected_name, variant) in &variants {
        let actual = canonical_primitive_name(variant)?;

        check_condition!(
            !actual.is_empty(),
            "canonical_primitive_name must return non-empty string for {}",
            expected_name
        );

        check_assert_eq!(
            actual,
            *expected_name,
            "canonical_primitive_name for {:?} must return {:?}",
            std::mem::discriminant(variant),
            expected_name
        );

        check_condition!(
            !seen_names.contains(&actual),
            "canonical_primitive_name must return distinct names; duplicate: '{}'",
            actual
        );

        seen_names.push(actual);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1024,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn proptest_wait_digest_step_level_idempotent(
        (event, timeout) in wait_field_strategy()
    ) {
        let wait = StepPrimitive::Wait { event, timeout };

        let mut hasher1 = Hasher::new();
        if let Err(error) = digest_step_primitive(&mut hasher1, &wait) {
            return Err(TestCaseError::fail(format!("first digest failed: {error:?}")));
        }
        let digest1 = hasher1.finalize();

        let mut hasher2 = Hasher::new();
        if let Err(error) = digest_step_primitive(&mut hasher2, &wait) {
            return Err(TestCaseError::fail(format!("second digest failed: {error:?}")));
        }
        let digest2 = hasher2.finalize();

        prop_assert_eq!(digest1, digest2,
            "digest_step_primitive must produce identical digests when called twice \
             with the same Wait input");
    }
}

fn wait_slot_strategy() -> impl Strategy<Value = String> {
    (0u8..=255u8).prop_map(|n| n.to_string())
}

fn wait_field_strategy() -> impl Strategy<Value = (Option<String>, Option<String>)> {
    (
        wait_slot_strategy(),
        wait_slot_strategy(),
        any::<u8>(),
        any::<u8>(),
    )
        .prop_map(|(e, t, eb, tb)| {
            let event = if eb % 3 == 0 { None } else { Some(e) };
            let timeout = if tb % 3 == 0 { None } else { Some(t) };
            (event, timeout)
        })
        .prop_filter("at least one wait field must be Some", |(e, t)| {
            e.is_some() || t.is_some()
        })
}
