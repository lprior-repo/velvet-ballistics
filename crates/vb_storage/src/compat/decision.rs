#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum CompatDecisionCode {
    AllowIdentical = 100,
    AllowBackward = 101,
    AllowForward = 102,
    BlockMigrationRequired = 200,
    ReplayOnlyNoLiveEffects = 201,
    BlockRejected = 300,
}

impl CompatDecisionCode {
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::AllowIdentical => 100,
            Self::AllowBackward => 101,
            Self::AllowForward => 102,
            Self::BlockMigrationRequired => 200,
            Self::ReplayOnlyNoLiveEffects => 201,
            Self::BlockRejected => 300,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompatInputs {
    pub boundary: CompatBoundary,
    pub held: SchemaVersion,
    pub required: SchemaVersion,
    pub migration_available: bool,
    pub replay_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompatDigests {
    pub rule_digest: [u8; 32],
    pub old_schema_digest: [u8; 32],
    pub new_schema_digest: [u8; 32],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Classification {
    pub class: CompatibilityClass,
    pub rule: CompatRule,
    pub code: CompatDecisionCode,
}

#[must_use]
pub const fn classify(inputs: CompatInputs) -> Classification {
    if inputs.held.major == inputs.required.major
        && inputs.held.minor == inputs.required.minor
        && inputs.held.patch == inputs.required.patch
    {
        return Classification {
            class: CompatibilityClass::Identical,
            rule: CompatRule::IdenticalVersions,
            code: CompatDecisionCode::AllowIdentical,
        };
    }
    if inputs.held.major == inputs.required.major {
        if inputs.required.minor > inputs.held.minor
            || (inputs.required.minor == inputs.held.minor
                && inputs.required.patch > inputs.held.patch)
        {
            return Classification {
                class: CompatibilityClass::BackwardCompatible,
                rule: CompatRule::SameMajorNewerConsumer,
                code: CompatDecisionCode::AllowBackward,
            };
        }
        return Classification {
            class: CompatibilityClass::ForwardCompatible,
            rule: CompatRule::SameMajorOlderConsumer,
            code: CompatDecisionCode::AllowForward,
        };
    }
    if inputs.migration_available {
        return Classification {
            class: CompatibilityClass::MigrationRequired,
            rule: CompatRule::MajorChangeMigrationAvailable,
            code: CompatDecisionCode::BlockMigrationRequired,
        };
    }
    if inputs.replay_only {
        return Classification {
            class: CompatibilityClass::ReplayOnly,
            rule: CompatRule::MajorChangeReplayOnly,
            code: CompatDecisionCode::ReplayOnlyNoLiveEffects,
        };
    }
    Classification {
        class: CompatibilityClass::Rejected,
        rule: CompatRule::MajorChangeUnsupported,
        code: CompatDecisionCode::BlockRejected,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CompatError {
    #[error("compatibility blocked at {boundary:?}: migration required")]
    MigrationRequired {
        boundary: CompatBoundary,
    },
    #[error(
        "compatibility blocked at {boundary:?}: replay-only data cannot authorize live effects"
    )]
    ReplayOnlyLiveEffect {
        boundary: CompatBoundary,
    },
    #[error("compatibility blocked at {boundary:?}: versions rejected")]
    Rejected {
        boundary: CompatBoundary,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompatDecision {
    pub boundary: CompatBoundary,
    pub class: CompatibilityClass,
    pub rule: CompatRule,
    pub rule_digest: [u8; 32],
    pub old_schema_digest: [u8; 32],
    pub new_schema_digest: [u8; 32],
    pub decision_code: CompatDecisionCode,
}

impl CompatDecision {
    #[must_use]
    pub const fn decide(inputs: CompatInputs, digests: CompatDigests) -> Self {
        let classification = classify(inputs);
        Self {
            boundary: inputs.boundary,
            class: classification.class,
            rule: classification.rule,
            rule_digest: digests.rule_digest,
            old_schema_digest: digests.old_schema_digest,
            new_schema_digest: digests.new_schema_digest,
            decision_code: classification.code,
        }
    }

    pub const fn authorize_live_effect(self) -> Result<(), CompatError> {
        if self.class.authorizes_live_effect() {
            return Ok(());
        }
        match self.class {
            CompatibilityClass::MigrationRequired => Err(CompatError::MigrationRequired {
                boundary: self.boundary,
            }),
            CompatibilityClass::ReplayOnly => Err(CompatError::ReplayOnlyLiveEffect {
                boundary: self.boundary,
            }),
            CompatibilityClass::Rejected => Err(CompatError::Rejected {
                boundary: self.boundary,
            }),
            CompatibilityClass::Identical
            | CompatibilityClass::BackwardCompatible
            | CompatibilityClass::ForwardCompatible => Ok(()),
        }
    }

    pub const fn authorize_replay(self) -> Result<(), CompatError> {
        if self.class.authorizes_replay() {
            Ok(())
        } else {
            Err(CompatError::Rejected {
                boundary: self.boundary,
            })
        }
    }

    #[must_use]
    pub const fn blocks_dispatch(self) -> bool {
        self.class.blocks_dispatch()
    }
}
