use super::*;

#[test]
fn direct_digest_collect_variable_field() -> Result<(), Box<dyn std::error::Error>> {
    let collect_a = make_collect("x", "items", Some(10), Some(50), vec![]);
    let collect_b = make_collect("y", "items", Some(10), Some(50), vec![]);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different variable fields must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_source_field() -> Result<(), Box<dyn std::error::Error>> {
    let collect_a = make_collect("x", "items_a", Some(10), Some(50), vec![]);
    let collect_b = make_collect("x", "items_b", Some(10), Some(50), vec![]);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different source fields must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_pages_field() -> Result<(), Box<dyn std::error::Error>> {
    let collect_a = make_collect("x", "items", Some(10), Some(50), vec![]);
    let collect_b = make_collect("x", "items", Some(999), Some(50), vec![]);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different pages fields must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_pages_none_equiv_some1() -> Result<(), Box<dyn std::error::Error>> {
    let collect_a = make_collect("x", "items", None, Some(50), vec![]);
    let collect_b = make_collect("x", "items", Some(1), Some(50), vec![]);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_eq!(
        digest_a,
        digest_b,
        "pages None and Some(1) lower to limit=1 and must share a digest"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_items_field() -> Result<(), Box<dyn std::error::Error>> {
    let collect_a = make_collect("x", "items", Some(10), Some(50), vec![]);
    let collect_b = make_collect("x", "items", Some(10), Some(999), vec![]);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different items fields must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_items_none_equiv_some1() -> Result<(), Box<dyn std::error::Error>> {
    let collect_a = make_collect("x", "items", Some(10), None, vec![]);
    let collect_b = make_collect("x", "items", Some(10), Some(1), vec![]);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_eq!(
        digest_a,
        digest_b,
        "items None and Some(1) lower to page_size=1 and must share a digest"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_body_recursive() -> Result<(), Box<dyn std::error::Error>> {
    let body_a = vec![make_set_step("step_a", "a", "1")];
    let body_b = vec![make_set_step("step_b", "b", "1")];

    let collect_a = make_collect("x", "items", Some(10), Some(50), body_a);
    let collect_b = make_collect("x", "items", Some(10), Some(50), body_b);

    let digest_a = try_digest_primitive(&collect_a)?;
    let digest_b = try_digest_primitive(&collect_b)?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "different body step content must produce different digests via digest_step_primitive"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_idempotence() -> Result<(), Box<dyn std::error::Error>> {
    let collect = make_collect("x", "items", Some(10), Some(50), vec![]);

    let digest_a = try_digest_primitive(&collect)?;
    let digest_b = try_digest_primitive(&collect)?;

    check_assert_eq!(
        digest_a,
        digest_b,
        "same StepPrimitive::Collect must produce same digest (idempotence)"
    );
    Ok(())
}

#[test]
fn direct_digest_collect_repeated_calls_same_digest() -> Result<(), Box<dyn std::error::Error>> {
    let collect = make_collect("x", "items", Some(10), Some(50), vec![]);

    let d1 = try_digest_primitive(&collect)?;
    let d2 = try_digest_primitive(&collect)?;
    let d3 = try_digest_primitive(&collect)?;

    check_assert_eq!(d1, d2, "first and second call must match");
    check_assert_eq!(d2, d3, "second and third call must match");
    Ok(())
}

#[test]
fn direct_digest_collect_empty_vs_nonempty_body() -> Result<(), Box<dyn std::error::Error>> {
    let body = vec![make_set_step("inner", "x", "1")];

    let collect_empty = make_collect("x", "items", Some(10), Some(50), vec![]);
    let collect_nonempty = make_collect("x", "items", Some(10), Some(50), body);

    let digest_empty = try_digest_primitive(&collect_empty)?;
    let digest_nonempty = try_digest_primitive(&collect_nonempty)?;

    check_assert_ne!(
        digest_empty,
        digest_nonempty,
        "empty body vs non-empty body must produce different digests via digest_step_primitive"
    );
    Ok(())
}
