//! Assertions for fallible test cases. Each expression is evaluated once,
//! comparison operands are borrowed, and failures propagate to the harness.

/// Check a test condition and return a diagnostic error on failure.
#[macro_export]
macro_rules! ensure {
    ($condition:expr $(,)?) => {
        $crate::ensure!($condition, "{}", stringify!($condition))
    };
    ($condition:expr, $($msg:tt)+) => {{
        if !$condition {
            Err(format!("{}:{}: {}", file!(), line!(), format_args!($($msg)+)))
        } else {
            Ok(())
        }
    }};
}

/// Check equality without unwinding a fallible test.
#[macro_export]
macro_rules! try_assert_eq {
    ($left:expr, $right:expr $(,)?) => {
        $crate::try_assert_eq!($left, $right, "expected equal values")
    };
    ($left:expr, $right:expr, $($msg:tt)+) => {{
        match (&$left, &$right) {
            (left, right) => $crate::ensure!(
                *left == *right,
                "{}\n  left: {:?}\n right: {:?}",
                format_args!($($msg)+), left, right
            ),
        }
    }};
}

/// Check inequality without unwinding a fallible test.
#[macro_export]
macro_rules! try_assert_ne {
    ($left:expr, $right:expr $(,)?) => {
        $crate::try_assert_ne!($left, $right, "expected different values")
    };
    ($left:expr, $right:expr, $($msg:tt)+) => {{
        match (&$left, &$right) {
            (left, right) => $crate::ensure!(
                !(*left == *right),
                "{}\n  left: {:?}\n right: {:?}",
                format_args!($($msg)+), left, right
            ),
        }
    }};
}

#[cfg(test)]
mod tests {
    #[test]
    fn failures_retain_values_and_context() {
        let result = try_assert_eq!("a", "b", "wrong input");
        assert!(matches!(result, Err(msg) if msg.contains("wrong input")
            && msg.contains("\"a\"") && msg.contains("\"b\"")));
        assert!(matches!(try_assert_ne!(7, 7), Err(msg) if msg.contains("7")));
        assert!(matches!(ensure!(false), Err(msg) if msg.contains("false")));
    }

    #[test]
    fn successful_checks_borrow_once_and_skip_failure_messages() {
        let mut values = [1, 2].into_iter();
        let label = String::from("third");
        assert_eq!(
            try_assert_eq!(values.next(), Some(1), "{:?}", values.next()),
            Ok(())
        );
        assert_eq!(values.next(), Some(2));
        assert_eq!(try_assert_ne!(label, "fourth"), Ok(()));
        assert_eq!(label, "third");
    }
}
