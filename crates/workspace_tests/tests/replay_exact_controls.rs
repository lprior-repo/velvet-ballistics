use velvet_ballistics_workspace_tests::replay_exact::{
    ActionBinding, Observation, StepRecord, compare,
};

const MODEL: &str = "---- MODULE ReplayControl ----\nAdvance == TRUE\nOther == TRUE\n====";

fn record(effects: Vec<String>) -> Result<StepRecord, String> {
    let seen = Observation {
        order: 1,
        action_id: "network.apply",
        pre_state: b"same pre-state",
        post_state: b"same final state",
        ordered_effects: effects,
        durable_outcome: "committed",
        virtual_time: std::time::Duration::from_nanos(10),
        rng_seed: 83,
        inputs: b"same input",
        io_completions: vec!["reply delivered".into()],
    };
    StepRecord::new("Advance", seen)
}

#[test]
fn replay_rejects_effect_reordering_with_the_same_final_state() -> Result<(), String> {
    let bindings = [ActionBinding {
        action_id: "network.apply",
        tla_action: "Advance",
    }];
    let expected = [record(vec!["AppendAnswer".into(), "Acknowledge".into()])?];
    let actual = [record(vec!["Acknowledge".into(), "AppendAnswer".into()])?];
    if expected[0].post_state != actual[0].post_state {
        return Err("negative control must preserve final state".into());
    }
    if compare(MODEL, &bindings, &expected, &actual).is_ok() {
        return Err("reordered effects were accepted".into());
    }
    Ok(())
}

#[test]
fn replay_rejects_a_dropped_tla_action_mapping() -> Result<(), String> {
    let bindings = [ActionBinding {
        action_id: "network.send",
        tla_action: "Advance",
    }];
    let expected = [record(vec!["SendRequest".into()])?];
    let actual = expected.clone();
    if compare(MODEL, &bindings, &expected, &actual).is_ok() {
        return Err("unmapped production action was accepted".into());
    }
    Ok(())
}

mod ipc {
    use super::{Observation, StepRecord, compare};
    use std::{slice, time::Duration};
    use velvet_ballistics_workspace_tests::replay_exact::{IPC_ACTION_BINDINGS, record_step};

    const MODEL: &str = include_str!("../../../specs/tla/IpcDurability.tla");
    const ROWS: &str = include_str!("fixtures/ipc_durability.txt");

    // Strict synchronizes each step. Cut 4 reopens immediately after Drive.
    fn row(turn: &str, operation: &str) -> Result<&'static str, String> {
        let prefix = format!("SubmitRunInline|direct|Strict|16|4|{turn}|{operation}|");
        let mut rows = ROWS.lines().filter(|line| line.starts_with(&prefix));
        match (rows.next(), rows.next()) {
            (Some(line), None) => Ok(line),
            _ => Err(format!("expected one TLC row for {prefix}")),
        }
    }

    fn field(row: &str, index: usize) -> Result<&str, String> {
        row.split('|')
            .nth(index)
            .ok_or_else(|| format!("short IPC row: {row}"))
    }

    // Compare the production recorder against a literal StepRecord, not a
    // second call to the same constructor. The stable suffix is ordered.
    fn baseline(
        previous: &str,
        current: &str,
        action_id: &str,
        tla_action: &str,
        effects: &[&str],
    ) -> Result<(StepRecord, StepRecord), String> {
        let before = field(previous, 13)?;
        let after = field(current, 13)?;
        let suffix = after.strip_prefix(before).ok_or("lost stable IPC prefix")?;
        let observed = match suffix {
            "" => Vec::new(),
            _ => suffix
                .strip_prefix('/')
                .ok_or("partial IPC effect")?
                .split('/')
                .map(str::to_owned)
                .collect(),
        };
        let millis = field(current, 9)?
            .parse::<u64>()
            .map_err(|e| e.to_string())?;
        let outcome = format!("{}:{}", field(current, 6)?, field(current, 7)?);
        let delivery = field(current, 8)?;
        let expected = StepRecord {
            order: 1,
            action_id: action_id.into(),
            tla_action: tla_action.into(),
            pre_state: *blake3::hash(before.as_bytes()).as_bytes(),
            post_state: *blake3::hash(after.as_bytes()).as_bytes(),
            ordered_effects: effects.iter().copied().map(str::to_owned).collect(),
            durable_outcome: outcome.clone(),
            virtual_time_ns: millis.checked_mul(1_000_000).ok_or("IPC time overflow")?,
            rng_seed: 0,
            input_digest: *blake3::hash(current.as_bytes()).as_bytes(),
            io_completions: vec![delivery.into()],
        };
        let actual = record_step(
            IPC_ACTION_BINDINGS,
            Observation {
                order: 1,
                action_id,
                pre_state: before.as_bytes(),
                post_state: after.as_bytes(),
                ordered_effects: observed,
                durable_outcome: &outcome,
                virtual_time: Duration::from_millis(millis),
                rng_seed: 0,
                inputs: current.as_bytes(),
                io_completions: vec![delivery.into()],
            },
        )?;
        compare(
            MODEL,
            IPC_ACTION_BINDINGS,
            slice::from_ref(&expected),
            slice::from_ref(&actual),
        )?;
        Ok((expected, actual))
    }

    #[test]
    fn drive_rejects_reordered_effects_with_unchanged_state() -> Result<(), String> {
        let (expected, mut actual) = baseline(
            row("2", "Duplicate")?,
            row("3", "Drive")?,
            "ipc.advance.drive",
            "Advance",
            &["Started", "Answer42", "Succeeded"],
        )?;
        if actual.virtual_time_ns == 0 {
            return Err("Drive lost its modeled time".into());
        }
        actual.ordered_effects.reverse();
        if actual.pre_state != expected.pre_state || actual.post_state != expected.post_state {
            return Err("reordering changed the state transition".into());
        }
        match compare(MODEL, IPC_ACTION_BINDINGS, &[expected], &[actual]) {
            Err(reason) if reason.starts_with("trace step 1 differs:") => Ok(()),
            other => Err(format!("expected IPC effect-order refusal, got {other:?}")),
        }
    }

    #[test]
    fn recover_requires_its_production_binding() -> Result<(), String> {
        let (expected, actual) = baseline(
            row("4", "Reopen")?,
            row("5", "Recover")?,
            "ipc.recover",
            "Recover",
            &[],
        )?;
        let without_recover: Vec<_> = IPC_ACTION_BINDINGS
            .iter()
            .copied()
            .filter(|binding| binding.action_id != "ipc.recover")
            .collect();
        match compare(MODEL, &without_recover, &[expected], &[actual]) {
            Err(reason) if reason == "unmapped production action at step 1: ipc.recover" => Ok(()),
            other => Err(format!(
                "expected missing IPC Recover mapping, got {other:?}"
            )),
        }
    }
}
