#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum CompatibilityClass {
    Identical = 0,
    BackwardCompatible = 1,
    ForwardCompatible = 2,
    MigrationRequired = 3,
    ReplayOnly = 4,
    Rejected = 5,
}

impl CompatibilityClass {
    #[must_use]
    pub const fn authorizes_live_effect(self) -> bool {
        matches!(
            self,
            Self::Identical | Self::BackwardCompatible | Self::ForwardCompatible
        )
    }

    #[must_use]
    pub const fn authorizes_replay(self) -> bool {
        !matches!(self, Self::Rejected)
    }

    #[must_use]
    pub const fn blocks_dispatch(self) -> bool {
        matches!(self, Self::MigrationRequired | Self::Rejected)
    }
}
