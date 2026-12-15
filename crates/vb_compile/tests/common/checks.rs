// Fallible assertions preserve operands by reference, including non-Copy values.
// Failure returns an error to the test harness with source location and observed values.
#[macro_export]
macro_rules! check_assert_eq {
    ($left:expr, $right:expr $(, $($msg:tt)*)?) => {
        match (&$left, &$right) {
            (actual, expected) => {
                if *actual != *expected {
                    return Err(format!("{}:{}: {} != {}: {:?} != {:?} {}",
                        file!(), line!(), stringify!($left), stringify!($right),
                        actual, expected, check_message!($($($msg)*)?)).into());
                }
            }
        }
    };
}
#[macro_export]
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
#[macro_export]
macro_rules! check_condition {
    ($cond:expr $(, $($msg:tt)*)?) => {
        if !$cond {
            return Err(format!("{}:{}: {} failed {}",
                file!(), line!(), stringify!($cond), check_message!($($($msg)*)?)).into());
        }
    };
}
#[macro_export]
macro_rules! check_message {
    () => { "" };
    ($($msg:tt)+) => { format_args!($($msg)+) };
}
