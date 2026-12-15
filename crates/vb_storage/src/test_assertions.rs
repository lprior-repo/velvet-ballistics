pub(crate) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// Fallible assertions preserve operands by reference, including non-Copy values.
// Failure returns an error to the test harness with source location and observed values.
macro_rules! check_assert_eq {
    ($left:expr, $right:expr $(, $($msg:tt)*)?) => {
        match (&$left, &$right) {
            (actual, expected) => {
                if !(*actual == *expected) {
                    return Err(format!("{}:{}: {} != {}: {:?} != {:?} {}",
                        file!(), line!(), stringify!($left), stringify!($right),
                        actual, expected, check_message!($($($msg)*)?)).into());
                }
            }
        }
    };
}
macro_rules! check_assert_ne {
    ($left:expr, $right:expr $(, $($msg:tt)*)?) => {
        match (&$left, &$right) {
            (left, right) => {
                if *left == *right {
                    return Err(format!("{}:{}: {} and {} both equal {:?} {}",
                        file!(), line!(), stringify!($left), stringify!($right),
                        left, check_message!($($($msg)*)?)).into());
                }
            }
        }
    };
}
macro_rules! check_condition {
    ($cond:expr $(, $($msg:tt)*)?) => {
        if !$cond {
            return Err(format!("{}:{}: {} failed {}",
                file!(), line!(), stringify!($cond), check_message!($($($msg)*)?)).into());
        }
    };
}
macro_rules! check_message {
    () => { "" };
    ($($msg:tt)+) => { format_args!($($msg)+) };
}

#[cfg(test)]
mod tests {
    use super::TestResult;

    fn check_pair(left: &str, right: &str, allowed: bool) -> TestResult {
        check_assert_eq!(left, right, "value mismatch");
        check_assert_ne!(left, "blocked", "forbidden value");
        check_condition!(allowed, "condition failed");
        Ok(())
    }

    #[test]
    fn fallible_assertions_report_the_first_failed_check() {
        assert_eq!(
            check_pair("ok", "ok", true).map_err(|e| e.to_string()),
            Ok(())
        );
        for (left, right, message) in [
            ("a", "b", "value mismatch"),
            ("blocked", "blocked", "forbidden value"),
            ("ok", "ok", "condition failed"),
        ] {
            let error = check_pair(left, right, false)
                .err()
                .map(|err| err.to_string());
            assert_eq!(
                error.as_deref().map(|text| text.ends_with(message)),
                Some(true),
                "{error:?}"
            );
        }
    }
}
