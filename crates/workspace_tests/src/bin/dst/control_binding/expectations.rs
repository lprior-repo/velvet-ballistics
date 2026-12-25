use super::{Domains, Key, key};
use std::collections::BTreeSet;

pub(super) fn expected_domain(domains: &Domains) -> Result<BTreeSet<Key>, String> {
    let mut expected = BTreeSet::new();
    for before in &domains.step_states {
        for op in &domains.step_states {
            expected.insert(key("Step", "Frame", before, op));
            expected.insert(key("Step", "FrameMissingStep", before, op));
        }
    }
    for refusal in &domains.answer_refusals {
        expected.insert(key("AnswerGuard", refusal, "WaitingAnswer", "Answer"));
    }
    for before in &domains.lifecycle_states {
        for op in &domains.lifecycle_commands {
            expected.insert(key("Journal", "Lifecycle", before, op));
            if before != "Pending" {
                for corruption in ["ForeignRun", "SequenceGap"] {
                    expected.insert(key("HistoryGuard", corruption, before, op));
                }
            }
            expected.insert(key("Lifecycle", "Workflow", before, op));
        }
    }

    if !domains.runtime_states.iter().any(|state| state == "Failed") {
        return Err(
            "RuntimeState is missing Failed, whose stored-before case is excluded by the bounded shard model"
                .into(),
        );
    }
    let mut shard_ops = BTreeSet::new();
    for op in domains.runtime_events.iter().chain(&domains.runtime_states) {
        if !shard_ops.insert(op.as_str()) {
            return Err(format!(
                "RuntimeEvent and RuntimeState both define operation {op}"
            ));
        }
    }
    let mut shard_befores = vec!["None".to_owned()];
    shard_befores.extend(
        domains
            .runtime_states
            .iter()
            .filter(|state| state.as_str() != "Failed")
            .cloned(),
    );
    for owner in ["CheckedOut", "Installed"] {
        for before in &shard_befores {
            for op in &shard_ops {
                expected.insert(key("Shard", owner, before, op));
            }
        }
    }
    for owner in ["Missing", "Terminal"] {
        for op in &shard_ops {
            expected.insert(key("Shard", owner, "None", op));
        }
    }
    Ok(expected)
}
