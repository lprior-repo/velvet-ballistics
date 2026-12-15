use super::*;

#[test]
fn direct_digest_reduce_variable_field() -> Result<(), Box<dyn std::error::Error>> {
    let reduce_a = make_reduce("acc", "items", "0", vec![]);
    let reduce_b = make_reduce("result", "items", "0", vec![]);

    let digest_a = try_digest_primitive(&reduce_a)?;
    let digest_b = try_digest_primitive(&reduce_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different variable (accumulator) fields must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_reduce_input_field() -> Result<(), Box<dyn std::error::Error>> {
    let reduce_a = make_reduce("acc", "items_a", "0", vec![]);
    let reduce_b = make_reduce("acc", "items_b", "0", vec![]);

    let digest_a = try_digest_primitive(&reduce_a)?;
    let digest_b = try_digest_primitive(&reduce_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different input collection fields must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_reduce_initial_field() -> Result<(), Box<dyn std::error::Error>> {
    let reduce_a = make_reduce("acc", "items", "0", vec![]);
    let reduce_b = make_reduce("acc", "items", "1", vec![]);

    let digest_a = try_digest_primitive(&reduce_a)?;
    let digest_b = try_digest_primitive(&reduce_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different initial accumulator values must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_reduce_body_steps() -> Result<(), Box<dyn std::error::Error>> {
    let body_a = vec![make_set_step("step_a", "x", "1")];
    let body_b = vec![make_set_step("step_b", "y", "2")];

    let reduce_a = make_reduce("acc", "items", "0", body_a);
    let reduce_b = make_reduce("acc", "items", "0", body_b);

    let digest_a = try_digest_primitive(&reduce_a)?;
    let digest_b = try_digest_primitive(&reduce_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different body steps must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_reduce_empty_vs_nonempty_body() -> Result<(), Box<dyn std::error::Error>> {
    let body = vec![make_set_step("inner", "x", "1")];

    let reduce_empty = make_reduce("acc", "items", "0", vec![]);
    let reduce_nonempty = make_reduce("acc", "items", "0", body);

    let digest_empty = try_digest_primitive(&reduce_empty)?;
    let digest_nonempty = try_digest_primitive(&reduce_nonempty)?;

    check_assert_ne!(
        digest_empty,
        digest_nonempty,
        "empty body vs non-empty body must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_reduce_idempotence() -> Result<(), Box<dyn std::error::Error>> {
    let reduce = make_reduce("acc", "items", "0", vec![]);

    let digest_a = try_digest_primitive(&reduce)?;
    let digest_b = try_digest_primitive(&reduce)?;

    check_assert_eq!(
        digest_a,
        digest_b,
        "same StepPrimitive::Aggregate must produce same digest (idempotence)"
    );
    Ok(())
}

#[test]
fn direct_digest_reduce_repeated_calls_same_digest() -> Result<(), Box<dyn std::error::Error>> {
    let reduce = make_reduce("acc", "items", "0", vec![]);

    let d1 = try_digest_primitive(&reduce)?;
    let d2 = try_digest_primitive(&reduce)?;
    let d3 = try_digest_primitive(&reduce)?;

    check_assert_eq!(d1, d2, "first and second call must match");
    check_assert_eq!(d2, d3, "second and third call must match");
    Ok(())
}

#[test]
fn direct_digest_collect_vs_aggregate_different_sentinels() -> Result<(), Box<dyn std::error::Error>>
{
    let collect = StepPrimitive::Collect {
        variable: "x".to_string(),
        source: "items".to_string(),
        pages: None,
        items: None,
        body: vec![],
    };
    let aggregate = StepPrimitive::Aggregate {
        variable: "x".to_string(),
        input: "items".to_string(),
        initial: "0".to_string(),
        body: vec![],
    };

    let digest_collect = try_digest_primitive(&collect)?;
    let digest_aggregate = try_digest_primitive(&aggregate)?;

    check_assert_ne!(
        digest_collect,
        digest_aggregate,
        "Collect and Aggregate with similar fields must produce different digests (different sentinels)"
    );
    Ok(())
}
