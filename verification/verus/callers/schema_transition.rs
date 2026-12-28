const CALLS: [&str; 2] = ["schema_transition::transition", "schema_transition::live_refusal"];

#[path = "crates/vb_storage/src/compat/decision.rs"]
mod decision {
pub const fn classify(inputs: CompatInputs) -> Classification {
    use schema_transition::Transition;
    let held = inputs.held;
    let required = inputs.required;
    match schema_transition::transition(
        (held.major, held.minor, held.patch),
        (required.major, required.minor, required.patch),
        inputs.migration_available,
        inputs.replay_only,
    ) {
        Transition::Same => Classification {
            class: CompatibilityClass::Identical,
            rule: CompatRule::IdenticalVersions,
            code: CompatDecisionCode::AllowIdentical,
        },
        Transition::Upgrade => Classification {
            class: CompatibilityClass::BackwardCompatible,
            rule: CompatRule::SameMajorNewerConsumer,
            code: CompatDecisionCode::AllowBackward,
        },
        Transition::Downgrade => Classification {
            class: CompatibilityClass::ForwardCompatible,
            rule: CompatRule::SameMajorOlderConsumer,
            code: CompatDecisionCode::AllowForward,
        },
        Transition::Migrate => Classification {
            class: CompatibilityClass::MigrationRequired,
            rule: CompatRule::MajorChangeMigrationAvailable,
            code: CompatDecisionCode::BlockMigrationRequired,
        },
        Transition::Replay => Classification {
            class: CompatibilityClass::ReplayOnly,
            rule: CompatRule::MajorChangeReplayOnly,
            code: CompatDecisionCode::ReplayOnlyNoLiveEffects,
        },
        Transition::Reject => Classification {
            class: CompatibilityClass::Rejected,
            rule: CompatRule::MajorChangeUnsupported,
            code: CompatDecisionCode::BlockRejected,
        },
    }
}
impl CompatDecision {
    pub const fn authorize_live_effect(self) -> Result<(), CompatError> {
        use schema_transition::{Refusal, Transition};
        let step = match self.class {
            CompatibilityClass::Identical => Transition::Same,
            CompatibilityClass::BackwardCompatible => Transition::Upgrade,
            CompatibilityClass::ForwardCompatible => Transition::Downgrade,
            CompatibilityClass::MigrationRequired => Transition::Migrate,
            CompatibilityClass::ReplayOnly => Transition::Replay,
            CompatibilityClass::Rejected => Transition::Reject,
        };
        let boundary = self.boundary;
        match schema_transition::live_refusal(step) {
            None => Ok(()),
            Some(Refusal::Migration) => Err(CompatError::MigrationRequired { boundary }),
            Some(Refusal::ReplayOnly) => Err(CompatError::ReplayOnlyLiveEffect { boundary }),
            Some(Refusal::Rejected) => Err(CompatError::Rejected { boundary }),
        }
    }
}
}
