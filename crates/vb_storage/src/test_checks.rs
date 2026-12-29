#[path = "../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
pub(crate) mod tlc_paths;

#[track_caller]
pub(super) fn compare<T: PartialEq + std::fmt::Debug>(
    actual: T,
    expected: T,
) -> Result<(), String> {
    if actual != expected {
        return Err(format!(
            "{}: expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        ));
    }
    Ok(())
}

#[track_caller]
pub(super) fn require(condition: bool, message: impl std::fmt::Display) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("{}: {message}", std::panic::Location::caller()))
    }
}
