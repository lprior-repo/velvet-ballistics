#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingRunStateComponent {
    Workflow,
    Store,
    ActionAttempts,
    Admission,
    CollectStates,
    ActionContracts,
    ActionAbiDigests,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MissingRunStateComponents {
    pub workflow: bool,
    pub store: bool,
    pub action_attempts: bool,
    pub admission: bool,
    pub collect_states: bool,
    pub action_contracts: bool,
    pub action_abi_digests: bool,
}

impl MissingRunStateComponents {
    pub const ALL: Self = Self {
        workflow: true,
        store: true,
        action_attempts: true,
        admission: true,
        collect_states: true,
        action_contracts: true,
        action_abi_digests: true,
    };

    pub const NONE: Self = Self {
        workflow: false,
        store: false,
        action_attempts: false,
        admission: false,
        collect_states: false,
        action_contracts: false,
        action_abi_digests: false,
    };

    #[must_use]
    pub const fn single(component: MissingRunStateComponent) -> Self {
        match component {
            MissingRunStateComponent::Workflow => Self {
                workflow: true,
                ..Self::NONE
            },
            MissingRunStateComponent::Store => Self {
                store: true,
                ..Self::NONE
            },
            MissingRunStateComponent::ActionAttempts => Self {
                action_attempts: true,
                ..Self::NONE
            },
            MissingRunStateComponent::Admission => Self {
                admission: true,
                ..Self::NONE
            },
            MissingRunStateComponent::CollectStates => Self {
                collect_states: true,
                ..Self::NONE
            },
            MissingRunStateComponent::ActionContracts => Self {
                action_contracts: true,
                ..Self::NONE
            },
            MissingRunStateComponent::ActionAbiDigests => Self {
                action_abi_digests: true,
                ..Self::NONE
            },
        }
    }
}
