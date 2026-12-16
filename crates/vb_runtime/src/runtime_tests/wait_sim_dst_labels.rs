// Binds the reference model to the TLC-exported edges of specs/StrictTimerRecovery.tla.
//
// Each fixture line is a whitespace-separated sequence of two-character labels.
// The first character is the edge kind and the second is the durable phase the
// edge reaches: 1 = W1, G = R1, 2 = W2, H = R2, 0 = Done. The translation follows
// crates/vb_runtime/src/runtime_tests/strict_timer_recovery.rs:
//   F2 / F0  deliver the first / second token and drive the tick (success).
//   XG / XH  deliver the token while the next wait-2 schedule / finish batch is
//            refused. The refused tick leaves the run in R1 / R2.
//   R1 / R2 / R0  cold restart from W1 / W2-or-R1 / Done-or-R2.
//   S2 / S0  deliver the stale first token in W2 / Done. The shard rejects it.
// Every line starts at Init, which the translation reaches with Submit and Tick.

#[derive(Clone, Copy, Debug)]
enum LabelExpect {
    Accepted,
    Refused,
    Stale,
}

fn expectation_met(outcome: &Outcome, expect: LabelExpect) -> bool {
    match expect {
        LabelExpect::Accepted => *outcome == Outcome::Accepted,
        LabelExpect::Refused => *outcome == Outcome::Refused,
        LabelExpect::Stale => matches!(outcome, Outcome::InvalidTimerFire | Outcome::RunNotFound),
    }
}

/// The operations a label stands for, each with the outcome the edge requires,
/// and the durable phase the label reaches.
fn translate_label(label: &str) -> Result<(Vec<(Op, LabelExpect)>, Phase), String> {
    use LabelExpect::{Accepted, Refused, Stale};
    match label {
        "F2" => Ok((
            vec![(Op::FireFirst, Accepted), (Op::Tick, Accepted)],
            Phase::W2,
        )),
        "F0" => Ok((
            vec![(Op::FireSecond, Accepted), (Op::Tick, Accepted)],
            Phase::Done,
        )),
        "XG" => Ok((
            vec![
                (Op::ArmRefusal, Accepted),
                (Op::FireFirst, Accepted),
                (Op::Tick, Refused),
            ],
            Phase::R1,
        )),
        "XH" => Ok((
            vec![
                (Op::ArmFinishRefusal, Accepted),
                (Op::FireSecond, Accepted),
                (Op::Tick, Refused),
            ],
            Phase::R2,
        )),
        "R1" => Ok((vec![(Op::Reopen, Accepted)], Phase::W1)),
        "R2" => Ok((vec![(Op::Reopen, Accepted)], Phase::W2)),
        "R0" => Ok((vec![(Op::Reopen, Accepted)], Phase::Done)),
        "S2" => Ok((vec![(Op::FireFirst, Stale)], Phase::W2)),
        "S0" => Ok((vec![(Op::FireFirst, Stale)], Phase::Done)),
        other => Err(format!("label {other:?} has no operation translation")),
    }
}

#[test]
fn wait_sim_dst_agrees_with_strict_timer_model() -> TestCaseResult {
    let text = include_str!("../../tests/fixtures/strict_timer_recovery.txt");
    let mut checked = 0usize;
    for line in text.lines() {
        let labels: Vec<&str> = line.split_whitespace().collect();
        if labels.is_empty() {
            return Err(TestCaseError::fail("fixture line has no labels"));
        }
        let mut model = Model::start();
        let mut schedule = vec![Op::Submit, Op::Tick];
        for op in &schedule {
            let (outcome, next) = model.step(*op, Variant::Reference);
            prop_assert_eq!(outcome, Outcome::Accepted, "Init prefix {:?}", op);
            model = next;
        }
        prop_assert_eq!(model.phase, Phase::W1, "Init reaches W1");
        for label in labels {
            let (steps, target) = translate_label(label)
                .map_err(|error| TestCaseError::fail(format!("line {line:?}: {error}")))?;
            for (op, expect) in steps {
                let (outcome, next) = model.step(op, Variant::Reference);
                prop_assert!(
                    expectation_met(&outcome, expect),
                    "line {line:?}, label {label}: {op:?} gave {outcome:?}, expected {expect:?}"
                );
                model = next;
                schedule.push(op);
            }
            prop_assert_eq!(
                model.phase,
                target,
                "line {:?}, label {} ends in the wrong durable phase",
                line,
                label
            );
        }
        match run_schedule(&schedule, Variant::Reference)? {
            Ok(_) => {}
            Err(divergence) => {
                return Err(TestCaseError::fail(format!(
                    "line {line:?}: production diverged at op {} ({}): {}",
                    divergence.index, divergence.kind, divergence.reason
                )));
            }
        }
        checked = checked.saturating_add(1);
    }
    prop_assert!(checked > 0, "fixture has no lines");
    Ok(())
}
