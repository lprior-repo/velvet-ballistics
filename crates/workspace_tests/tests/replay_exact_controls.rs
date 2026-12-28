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
