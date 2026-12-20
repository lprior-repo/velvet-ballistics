use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActionBinding {
    pub(crate) action_id: &'static str,
    pub(crate) tla_action: &'static str,
}

pub(crate) const IPC_ACTION_BINDINGS: &[ActionBinding] = &[
    ActionBinding {
        action_id: "ipc.advance.mismatch",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.advance.submit",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.advance.duplicate",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.advance.drive",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.advance.cancel",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.advance.commit",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.advance.flush",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "ipc.reopen",
        tla_action: "Reopen",
    },
    ActionBinding {
        action_id: "ipc.recover",
        tla_action: "Recover",
    },
    ActionBinding {
        action_id: "ipc.resume",
        tla_action: "Resume",
    },
    ActionBinding {
        action_id: "ipc.seal",
        tla_action: "Seal",
    },
];

pub(crate) const NETWORK_ACTION_BINDINGS: &[ActionBinding] = &[
    ActionBinding {
        action_id: "network.partition",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.send",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.timeout",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.repair",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.hold",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.release",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.block_reply",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.heal_reply",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.receive",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.apply",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.reply",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.ack",
        tla_action: "Advance",
    },
    ActionBinding {
        action_id: "network.reopen",
        tla_action: "Advance",
    },
];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct StepRecord {
    pub(crate) order: u64,
    pub(crate) action_id: String,
    pub(crate) tla_action: String,
    pub(crate) pre_state: [u8; 32],
    pub(crate) post_state: [u8; 32],
    pub(crate) ordered_effects: Vec<String>,
    pub(crate) durable_outcome: String,
    pub(crate) virtual_time_ns: u64,
    pub(crate) rng_seed: u64,
    pub(crate) input_digest: [u8; 32],
    pub(crate) io_completions: Vec<String>,
}

impl StepRecord {
    pub(crate) fn observed(
        order: u64,
        action_id: impl Into<String>,
        tla_action: impl Into<String>,
        pre_state: &[u8],
        post_state: &[u8],
        ordered_effects: Vec<String>,
        durable_outcome: impl Into<String>,
        virtual_time: std::time::Duration,
        rng_seed: u64,
        inputs: &[u8],
        io_completions: Vec<String>,
    ) -> Result<Self, String> {
        let virtual_time_ns = u64::try_from(virtual_time.as_nanos())
            .map_err(|_| "virtual time exceeds nanosecond trace field")?;
        Ok(Self::new(
            order,
            action_id,
            tla_action,
            pre_state,
            post_state,
            ordered_effects,
            durable_outcome,
            virtual_time_ns,
            rng_seed,
            inputs,
            io_completions,
        ))
    }

    pub(crate) fn new(
        order: u64,
        action_id: impl Into<String>,
        tla_action: impl Into<String>,
        pre_state: &[u8],
        post_state: &[u8],
        ordered_effects: Vec<String>,
        durable_outcome: impl Into<String>,
        virtual_time_ns: u64,
        rng_seed: u64,
        inputs: &[u8],
        io_completions: Vec<String>,
    ) -> Self {
        Self {
            order,
            action_id: action_id.into(),
            tla_action: tla_action.into(),
            pre_state: digest(pre_state),
            post_state: digest(post_state),
            ordered_effects,
            durable_outcome: durable_outcome.into(),
            virtual_time_ns,
            rng_seed,
            input_digest: digest(inputs),
            io_completions,
        }
    }
}

pub(crate) fn record_step(
    bindings: &[ActionBinding],
    order: u64,
    action_id: &str,
    pre_state: &[u8],
    post_state: &[u8],
    ordered_effects: Vec<String>,
    durable_outcome: &str,
    virtual_time: std::time::Duration,
    rng_seed: u64,
    inputs: &[u8],
    io_completions: Vec<String>,
) -> Result<StepRecord, String> {
    let binding = bindings
        .iter()
        .find(|binding| binding.action_id == action_id)
        .ok_or_else(|| format!("unmapped production action: {action_id}"))?;
    StepRecord::observed(
        order,
        action_id,
        binding.tla_action,
        pre_state,
        post_state,
        ordered_effects,
        durable_outcome,
        virtual_time,
        rng_seed,
        inputs,
        io_completions,
    )
}

pub(crate) fn ipc_step(
    order: u64,
    action_id: &str,
    pre_state: &[u8],
    post_state: &[u8],
    ordered_effects: Vec<String>,
    durable_outcome: &str,
    virtual_time: std::time::Duration,
    rng_seed: u64,
    inputs: &[u8],
    io_completions: Vec<String>,
) -> Result<StepRecord, String> {
    record_step(
        IPC_ACTION_BINDINGS,
        order,
        action_id,
        pre_state,
        post_state,
        ordered_effects,
        durable_outcome,
        virtual_time,
        rng_seed,
        inputs,
        io_completions,
    )
}
pub(crate) fn digest(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

pub(crate) fn check_bindings(tla_model: &str, bindings: &[ActionBinding]) -> Result<(), String> {
    checked_bindings(tla_model, bindings).map(|_| ())
}

pub(crate) fn compare(
    tla_model: &str,
    bindings: &[ActionBinding],
    expected: &[StepRecord],
    actual: &[StepRecord],
) -> Result<(), String> {
    let bindings = checked_bindings(tla_model, bindings)?;
    if expected.is_empty() {
        return Err("exact replay has no transition steps".into());
    }
    if expected.len() != actual.len() {
        return Err(format!(
            "trace step count differs: expected {}, actual {}",
            expected.len(),
            actual.len()
        ));
    }
    let mut previous_time = None;
    let mut expected_post = None;
    let mut actual_post = None;
    for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        let order = u64::try_from(index + 1).map_err(|_| "trace order exceeds u64")?;
        validate_step_binding(index, expected, &bindings)?;
        validate_step_binding(index, actual, &bindings)?;
        if expected.order != order || actual.order != order {
            return Err(format!("noncontiguous trace order at step {}", index + 1));
        }
        if previous_time.is_some_and(|time| expected.virtual_time_ns < time) {
            return Err(format!(
                "expected virtual time moved backwards at step {}",
                index + 1
            ));
        }
        if previous_time.is_some_and(|time| actual.virtual_time_ns < time) {
            return Err(format!(
                "actual virtual time moved backwards at step {}",
                index + 1
            ));
        }
        if expected_post.is_some_and(|state| expected.pre_state != state) {
            return Err(format!("expected state chain breaks at step {}", index + 1));
        }
        if actual_post.is_some_and(|state| actual.pre_state != state) {
            return Err(format!("actual state chain breaks at step {}", index + 1));
        }
        if expected != actual {
            return Err(format!(
                "trace step {} differs: expected {expected:?}, actual {actual:?}",
                index + 1
            ));
        }
        previous_time = Some(actual.virtual_time_ns);
        expected_post = Some(expected.post_state);
        actual_post = Some(actual.post_state);
    }
    Ok(())
}

fn checked_bindings<'a>(
    tla_model: &str,
    bindings: &'a [ActionBinding],
) -> Result<BTreeMap<&'a str, &'a str>, String> {
    let mut by_id = BTreeMap::new();
    let mut tla_actions = BTreeMap::new();
    for binding in bindings {
        if binding.action_id.is_empty() || binding.tla_action.is_empty() {
            return Err("empty replay action binding".into());
        }
        if by_id
            .insert(binding.action_id, binding.tla_action)
            .is_some()
        {
            return Err(format!(
                "duplicate replay action binding: {}",
                binding.action_id
            ));
        }
        tla_actions.insert(binding.tla_action, ());
    }
    for action in tla_actions.keys() {
        let declaration = format!("{action} ==");
        if !tla_model
            .lines()
            .any(|line| line.trim_start().starts_with(&declaration))
        {
            return Err(format!("TLA+ action is not declared: {action}"));
        }
    }
    Ok(by_id)
}

fn validate_step_binding(
    index: usize,
    step: &StepRecord,
    bindings: &BTreeMap<&str, &str>,
) -> Result<(), String> {
    if step.action_id.is_empty() || step.tla_action.is_empty() {
        return Err(format!("empty transition identity at step {}", index + 1));
    }
    let mapped = bindings.get(step.action_id.as_str()).ok_or_else(|| {
        format!(
            "unmapped production action at step {}: {}",
            index + 1,
            step.action_id
        )
    })?;
    if *mapped != step.tla_action {
        return Err(format!(
            "TLA+ action mapping differs at step {} for {}: mapped {}, recorded {}",
            index + 1,
            step.action_id,
            mapped,
            step.tla_action
        ));
    }
    Ok(())
}
