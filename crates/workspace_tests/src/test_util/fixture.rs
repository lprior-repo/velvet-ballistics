use crate::TestSetupError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureCapacity {
    pub value: usize,
}

impl FixtureCapacity {
    pub const MAX_CAPACITY: usize = 1024 * 1024;

    pub fn new(cap: usize) -> Result<Self, TestSetupError> {
        if cap == 0 {
            return Err(TestSetupError::InvalidCapacity(
                "capacity must be greater than zero".to_string(),
            ));
        }
        if cap > Self::MAX_CAPACITY {
            return Err(TestSetupError::InvalidCapacity(format!(
                "capacity {} exceeds maximum {}",
                cap,
                Self::MAX_CAPACITY
            )));
        }
        Ok(Self { value: cap })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_capacity_rejected() {
        let result = FixtureCapacity::new(0);
        assert!(matches!(result, Err(TestSetupError::InvalidCapacity(_))));
    }

    #[test]
    fn valid_capacity_accepted() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let cap = FixtureCapacity::new(100)?;
        crate::try_assert_eq!(cap.value, 100)?;
        Ok(())
    }

    #[test]
    fn max_capacity_boundary() {
        let result = FixtureCapacity::new(FixtureCapacity::MAX_CAPACITY);
        assert!(result.is_ok());
    }

    #[test]
    fn over_max_capacity_rejected() {
        let result = FixtureCapacity::new(FixtureCapacity::MAX_CAPACITY.saturating_add(1));
        assert!(matches!(result, Err(TestSetupError::InvalidCapacity(_))));
    }
}
