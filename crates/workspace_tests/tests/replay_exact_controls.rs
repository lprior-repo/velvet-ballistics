#[path = "../src/bin/dst/replay_exact.rs"]
mod replay_exact;

use replay_exact::{ActionBinding, StepRecord, compare};

const MODEL: &str = "---- MODULE ReplayControl ----\nAdvance == TRUE\nOther == TRUE\n====";

fn record(effects: Vec<String>) -> StepRecord {
    StepRecord::new(
        1,
        "network.apply",
        "Advance",
        b"same pre-state",
        b"same final state",
        effects,
        "committed",
        10,
        83,
        b"same input",
        vec!["reply delivered".into()],
    )
}

#[test]
fn replay_rejects_effect_reordering_with_the_same_final_state() -> Result<(), String> {
    let bindings = [ActionBinding {
        action_id: "network.apply",
        tla_action: "Advance",
    }];
    let expected = [record(vec!["AppendAnswer".into(), "Acknowledge".into()])];
    let actual = [record(vec!["Acknowledge".into(), "AppendAnswer".into()])];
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
    let expected = [record(vec!["SendRequest".into()])];
    let actual = expected.clone();
    if compare(MODEL, &bindings, &expected, &actual).is_ok() {
        return Err("unmapped production action was accepted".into());
    }
    Ok(())
}
