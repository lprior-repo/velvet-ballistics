// Fallible assertions preserve operands by reference, including non-Copy values.
// Failure returns an error to the test harness with source location and observed values.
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

// The lane API uses small typed errors that do not implement std::error::Error.
#[derive(Debug, thiserror::Error)]
pub(crate) enum LaneTestError {
    #[error("{0:?}")]
    Group(crate::execution_lanes::GroupError),
    #[error("{0:?}")]
    Lane(crate::execution_lanes::LaneError),
    #[error("{0}")]
    Assertion(String),
}

impl From<crate::execution_lanes::LaneError> for LaneTestError {
    fn from(error: crate::execution_lanes::LaneError) -> Self {
        Self::Lane(error)
    }
}
impl From<crate::execution_lanes::GroupError> for LaneTestError {
    fn from(error: crate::execution_lanes::GroupError) -> Self {
        Self::Group(error)
    }
}
impl From<String> for LaneTestError {
    fn from(message: String) -> Self {
        Self::Assertion(message)
    }
}
pub(crate) type LaneTestResult<T = ()> = Result<T, LaneTestError>;
