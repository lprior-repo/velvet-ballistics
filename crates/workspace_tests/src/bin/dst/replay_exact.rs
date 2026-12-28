use std::collections::BTreeMap;

// The exact step recorder and comparator are consumed only by the integration
// tests that include this file by path (tests/replay_exact_controls.rs and
// tests/dst_lifecycle_network/trace.rs). The dst binary itself only checks the
// bindings, so the recorder is compiled for test builds only.
#[cfg(test)]
#[path = "replay_exact/steps.rs"]
mod steps;
#[cfg(test)]
pub(crate) use steps::{StepRecord, compare, record_step};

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

pub(crate) fn check_bindings(tla_model: &str, bindings: &[ActionBinding]) -> Result<(), String> {
    checked_bindings(tla_model, bindings).map(|_| ())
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
