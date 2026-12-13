#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
#[non_exhaustive]
pub enum CompatBoundary {
    IrVersion = 0,
    ActionAbi = 1,
    InputOutputSchema = 2,
    PolicyInputSchema = 3,
    SignalSchema = 4,
    JournalEventVersion = 5,
    SnapshotVersion = 6,
    DebugMapVersion = 7,
    ResourceContract = 8,
    IncidentBundle = 9,
    SdkAbi = 10,
    ArtifactEnvelope = 11,
}

impl CompatBoundary {
    pub const ALL: [CompatBoundary; 12] = [
        CompatBoundary::IrVersion,
        CompatBoundary::ActionAbi,
        CompatBoundary::InputOutputSchema,
        CompatBoundary::PolicyInputSchema,
        CompatBoundary::SignalSchema,
        CompatBoundary::JournalEventVersion,
        CompatBoundary::SnapshotVersion,
        CompatBoundary::DebugMapVersion,
        CompatBoundary::ResourceContract,
        CompatBoundary::IncidentBundle,
        CompatBoundary::SdkAbi,
        CompatBoundary::ArtifactEnvelope,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::IrVersion => "ir_version",
            Self::ActionAbi => "action_abi",
            Self::InputOutputSchema => "input_output_schema",
            Self::PolicyInputSchema => "policy_input_schema",
            Self::SignalSchema => "signal_schema",
            Self::JournalEventVersion => "journal_event_version",
            Self::SnapshotVersion => "snapshot_version",
            Self::DebugMapVersion => "debug_map_version",
            Self::ResourceContract => "resource_contract",
            Self::IncidentBundle => "incident_bundle",
            Self::SdkAbi => "sdk_abi",
            Self::ArtifactEnvelope => "artifact_envelope",
        }
    }
}
