#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum CompatRule {
    IdenticalVersions = 0,
    SameMajorNewerConsumer = 1,
    SameMajorOlderConsumer = 2,
    MajorChangeMigrationAvailable = 3,
    MajorChangeReplayOnly = 4,
    MajorChangeUnsupported = 5,
}

impl CompatRule {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::IdenticalVersions => "identical_versions",
            Self::SameMajorNewerConsumer => "same_major_newer_consumer",
            Self::SameMajorOlderConsumer => "same_major_older_consumer",
            Self::MajorChangeMigrationAvailable => "major_change_migration_available",
            Self::MajorChangeReplayOnly => "major_change_replay_only",
            Self::MajorChangeUnsupported => "major_change_unsupported",
        }
    }
}
