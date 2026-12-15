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
