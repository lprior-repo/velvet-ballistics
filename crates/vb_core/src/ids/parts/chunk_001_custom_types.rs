#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(transparent)]
pub struct BranchIdx(u16);

impl BranchIdx {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    #[must_use]
    pub const fn is_first(self) -> bool {
        self.0 == 0
    }
}

impl From<u16> for BranchIdx {
    fn from(value: u16) -> Self {
        Self::new(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(transparent)]
pub struct FanoutLimit(u32);

impl FanoutLimit {
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    #[must_use]
    pub fn as_usize(self) -> usize {
        match usize::try_from(self.0) {
            Ok(v) => v,
            Err(_) => usize::MAX,
        }
    }
}

impl From<u32> for FanoutLimit {
    fn from(value: u32) -> Self {
        Self::new(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(transparent)]
pub struct MaxAttempts(u16);

impl MaxAttempts {
    pub fn try_new(value: u16) -> Result<Self, super::errors::EngineError> {
        if value == 0 {
            return Err(super::errors::EngineError::InvalidRepeatState {
                reason: super::errors::InvariantKind::MaxAttemptsCannotBeZero,
            });
        }
        Ok(Self(value))
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl From<u16> for MaxAttempts {
    fn from(value: u16) -> Self {
        Self(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(transparent)]
pub struct RetryCount(u16);

impl RetryCount {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }

    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(transparent)]
pub struct BranchCount(u16);

impl BranchCount {
    #[must_use]
    pub const fn new(value: u16) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl From<u16> for BranchCount {
    fn from(value: u16) -> Self {
        Self::new(value)
    }
}

impl RunId {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn shard_index(self, shard_count: u64) -> u64 {
        match self.0.checked_rem(shard_count) {
            Some(index) => index,
            None => 0,
        }
    }
}

impl SeqNo {
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(u64::MAX);

    #[must_use]
    pub const fn checked_add(self, rhs: u64) -> Option<Self> {
        match self.0.checked_add(rhs) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

impl StepIdx {
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(u16::MAX);

    #[must_use]
    pub const fn checked_add(self, rhs: u16) -> Option<Self> {
        match offset::forward(self.0, rhs) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

impl SlotIdx {
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(u16::MAX);

    #[must_use]
    pub const fn checked_add(self, rhs: u16) -> Option<Self> {
        match offset::forward(self.0, rhs) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

impl ConstIdx {
    #[must_use]
    pub const fn checked_add(self, rhs: u16) -> Option<Self> {
        match offset::forward(self.0, rhs) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct WorkflowDigest([u8; 32]);

impl WorkflowDigest {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(self) -> [u8; 32] {
        self.0
    }
}
