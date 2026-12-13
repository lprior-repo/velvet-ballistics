#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShardDirective {
    Continue,

    Suspend,

    Cancel,

    Barrier,

    Migrate { target: u32 },

    Shutdown,
}

impl ShardDirective {
    #[must_use]
    pub fn allows_admission(&self) -> bool {
        matches!(self, Self::Continue)
    }

    #[must_use]
    pub fn completes_current_work(&self) -> bool {
        matches!(self, Self::Suspend | Self::Barrier | Self::Migrate { .. })
    }

    #[must_use]
    pub fn has_migration_target(&self) -> bool {
        matches!(self, Self::Migrate { .. })
    }

    #[must_use]
    pub fn is_alive(&self) -> bool {
        !matches!(self, Self::Shutdown)
    }
}

#[cfg(test)]
mod tests;
