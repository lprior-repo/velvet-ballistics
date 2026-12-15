fn compare(actual: String, expected: &str) -> Result<String, String> {
    check_assert_eq!(actual, expected, "compare fixture");
    Ok(actual)
}

fn distinguish(actual: u8, expected: u8) -> Result<(), Box<dyn std::error::Error>> {
    check_assert_ne!(actual, expected, "distinct fixture");
    Ok(())
}

fn require_ready(ready: bool) -> Result<(), String> {
    check_condition!(ready, "fixture readiness");
    Ok(())
}

#[test]
fn fallible_checks_report_values_and_context_on_failure() {
    assert!(compare("left".into(), "right").is_err_and(|message| {
        message.contains("\"left\" != \"right\"") && message.contains("compare fixture")
    }));
    assert!(
        distinguish(42, 42)
            .is_err_and(|error| { error.to_string().contains("both equal 42 distinct fixture") })
    );
    assert!(
        require_ready(false)
            .is_err_and(|message| message.contains("ready failed fixture readiness"))
    );
}

#[test]
fn successful_checks_leave_the_compared_value_available() {
    assert_eq!(compare("same".into(), "same"), Ok("same".into()));
    assert_eq!(
        distinguish(41, 42).map_err(|error| error.to_string()),
        Ok(())
    );
    assert_eq!(require_ready(true), Ok(()));
}
