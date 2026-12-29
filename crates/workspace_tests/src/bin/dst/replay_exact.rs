use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionBinding {
    pub action_id: &'static str,
    pub tla_action: &'static str,
}

pub const IPC_ACTION_BINDINGS: &[ActionBinding] = &[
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

pub const NETWORK_ACTION_BINDINGS: &[ActionBinding] = &[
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
        tla_action: "Reopen",
    },
];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StepRecord {
    pub order: u64,
    pub action_id: String,
    pub tla_action: String,
    pub pre_state: [u8; 32],
    pub post_state: [u8; 32],
    pub ordered_effects: Vec<String>,
    pub durable_outcome: String,
    pub virtual_time_ns: u64,
    pub rng_seed: u64,
    pub input_digest: [u8; 32],
    pub io_completions: Vec<String>,
}

/// One observed transition, as the test that drives production sees it.
pub struct Observation<'a> {
    pub order: u64,
    pub action_id: &'a str,
    pub pre_state: &'a [u8],
    pub post_state: &'a [u8],
    pub ordered_effects: Vec<String>,
    pub durable_outcome: &'a str,
    pub virtual_time: std::time::Duration,
    pub rng_seed: u64,
    pub inputs: &'a [u8],
    pub io_completions: Vec<String>,
}

impl StepRecord {
    pub fn new(tla_action: &str, seen: Observation<'_>) -> Result<Self, String> {
        Ok(Self {
            order: seen.order,
            action_id: seen.action_id.to_owned(),
            tla_action: tla_action.to_owned(),
            pre_state: digest(seen.pre_state),
            post_state: digest(seen.post_state),
            ordered_effects: seen.ordered_effects,
            durable_outcome: seen.durable_outcome.to_owned(),
            virtual_time_ns: u64::try_from(seen.virtual_time.as_nanos())
                .map_err(|_| "virtual time exceeds nanosecond trace field")?,
            rng_seed: seen.rng_seed,
            input_digest: digest(seen.inputs),
            io_completions: seen.io_completions,
        })
    }
}

pub fn record_step(
    bindings: &[ActionBinding],
    seen: Observation<'_>,
) -> Result<StepRecord, String> {
    let mut matches = bindings
        .iter()
        .filter(|binding| binding.action_id == seen.action_id);
    let binding = matches
        .next()
        .ok_or_else(|| format!("unmapped production action: {}", seen.action_id))?;
    if matches.next().is_some() {
        return Err(format!(
            "duplicate replay action binding: {}",
            seen.action_id
        ));
    }
    StepRecord::new(binding.tla_action, seen)
}

pub fn digest(bytes: &[u8]) -> [u8; 32] {
    *blake3::hash(bytes).as_bytes()
}

pub fn check_bindings(tla_model: &str, bindings: &[ActionBinding]) -> Result<(), String> {
    checked_bindings(tla_model, bindings).map(|_| ())
}

pub fn compare(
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
    for (step, (expected, actual)) in (1_usize..).zip(expected.iter().zip(actual)) {
        let order = u64::try_from(step).map_err(|_| "trace order exceeds u64")?;
        validate_step_binding(step, expected, &bindings)?;
        validate_step_binding(step, actual, &bindings)?;
        if expected.order != order || actual.order != order {
            return Err(format!("noncontiguous trace order at step {}", step));
        }
        if previous_time.is_some_and(|time| expected.virtual_time_ns < time) {
            return Err(format!(
                "expected virtual time moved backwards at step {}",
                step
            ));
        }
        if previous_time.is_some_and(|time| actual.virtual_time_ns < time) {
            return Err(format!(
                "actual virtual time moved backwards at step {}",
                step
            ));
        }
        if expected_post.is_some_and(|state| expected.pre_state != state) {
            return Err(format!("expected state chain breaks at step {}", step));
        }
        if actual_post.is_some_and(|state| actual.pre_state != state) {
            return Err(format!("actual state chain breaks at step {}", step));
        }
        if expected != actual {
            return Err(format!(
                "trace step {} differs: expected {expected:?}, actual {actual:?}",
                step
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
    number: usize,
    step: &StepRecord,
    bindings: &BTreeMap<&str, &str>,
) -> Result<(), String> {
    if step.action_id.is_empty() || step.tla_action.is_empty() {
        return Err(format!("empty transition identity at step {}", number));
    }
    let mapped = bindings.get(step.action_id.as_str()).ok_or_else(|| {
        format!(
            "unmapped production action at step {}: {}",
            number, step.action_id
        )
    })?;
    if *mapped != step.tla_action {
        return Err(format!(
            "TLA+ action mapping differs at step {} for {}: mapped {}, recorded {}",
            number, step.action_id, mapped, step.tla_action
        ));
    }
    Ok(())
}
