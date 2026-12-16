// Compares the reference model with the TLC transition graph exported from
// specs/WaitRecovery.tla (crates/vb_runtime/tests/fixtures/wait_recovery.txt).
//
// Projection of a model state onto the fixture tuple (phase, pending, FIFO,
// armed bitmask). Fixture outcome classes:
//   Accepted            -> Accepted
//   InvalidTimerFire    -> InvalidTimerFire and RunNotFound (both are rejected deliveries)
//   Refused             -> Refused
//   QueueFull           -> Rejected("QueueFull") at enqueue
//   Rejected            -> any other Rejected label, at dispatch of a queued Submit
// The fixture's hidden counters (reopen, arm, duplicate-submit bounds) are not in
// the projection. The fixture bounds arms at ARM_BOUND, so a reverse gap whose
// source needs at least ARM_BOUND arms to reach is a bound artefact.

const WAIT_RECOVERY_FIXTURE: &str = include_str!("../../tests/fixtures/wait_recovery.txt");
const WAIT_RECOVERY_TRANSITIONS: usize = 820;
const WAIT_RECOVERY_AGREE: usize = 820;
const WAIT_RECOVERY_UNMATCHED: usize = 0;
const WAIT_RECOVERY_REVERSE_GAPS: usize = 90;
const WAIT_RECOVERY_UNREACHED: usize = 10;
const ARM_BOUND: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
struct WaitRecoveryLine {
    source: String,
    action: Op,
    outcome: &'static str,
    outcome_name: String,
    target: String,
}

impl WaitRecoveryLine {
    fn canonical(&self) -> String {
        format!(
            "{} {} {} -> {}",
            self.source,
            self.action.name(),
            self.outcome_name,
            self.target
        )
    }
}

fn fixture_class(outcome: &str) -> Result<&'static str, String> {
    match outcome {
        "Accepted" => Ok("A"),
        "InvalidTimerFire" => Ok("J"),
        "Refused" => Ok("R"),
        "QueueFull" => Ok("Q"),
        "Rejected" => Ok("X"),
        other => Err(format!("unknown fixture outcome {other:?}")),
    }
}

fn fixture_projection(tokens: &[&str]) -> Result<String, String> {
    let [phase, pending, queue, armed] = tokens else {
        return Err("projection needs four fields".to_owned());
    };
    if !["New", "W1", "R1", "W2", "R2", "Done"].contains(phase) {
        return Err(format!("unknown phase {phase:?}"));
    }
    if !["none", "first", "second"].contains(pending) {
        return Err(format!("unknown pending {pending:?}"));
    }
    let letters_ok = *queue == "-"
        || (queue.len() <= 2
            && queue
                .chars()
                .all(|letter| matches!(letter, 'U' | 'F' | 'S')));
    if !letters_ok {
        return Err(format!("unknown queue {queue:?}"));
    }
    if !["0", "1", "2", "3"].contains(armed) {
        return Err(format!("unknown armed {armed:?}"));
    }
    Ok(format!("{phase} {pending} {queue} {armed}"))
}

/// Strict parser: every non-comment line is one transition, the trailer must
/// match the number of transitions, and any other line is an error.
fn parse_wait_recovery(text: &str) -> Result<(Vec<WaitRecoveryLine>, usize), String> {
    let mut lines = Vec::new();
    let mut trailer = None;
    for raw in text.lines() {
        if let Some(rest) = raw.strip_prefix('#') {
            if let Some(counts) = rest.trim().strip_prefix("transitions=") {
                if trailer.is_some() {
                    return Err("duplicate trailer".to_owned());
                }
                let (count, states) = counts
                    .split_once(" states=")
                    .ok_or_else(|| format!("malformed trailer {raw:?}"))?;
                let count = count
                    .parse::<usize>()
                    .map_err(|error| format!("malformed trailer count: {error}"))?;
                states
                    .parse::<usize>()
                    .map_err(|error| format!("malformed trailer states: {error}"))?;
                trailer = Some(count);
            }
            continue;
        }
        if raw.trim().is_empty() {
            return Err("blank line in fixture".to_owned());
        }
        let tokens: Vec<&str> = raw.split_whitespace().collect();
        let [s0, s1, s2, s3, action, outcome, arrow, t0, t1, t2, t3] = tokens.as_slice() else {
            return Err(format!("line does not have eleven fields: {raw:?}"));
        };
        if *arrow != "->" {
            return Err(format!("missing arrow in {raw:?}"));
        }
        let action = Op::parse(action).ok_or_else(|| format!("unknown action in {raw:?}"))?;
        lines.push(WaitRecoveryLine {
            source: fixture_projection(&[s0, s1, s2, s3])?,
            action,
            outcome: fixture_class(outcome)?,
            outcome_name: (*outcome).to_owned(),
            target: fixture_projection(&[t0, t1, t2, t3])?,
        });
    }
    let declared = trailer.ok_or_else(|| "missing transitions trailer".to_owned())?;
    if declared != lines.len() {
        return Err(format!(
            "trailer declares {declared} transitions but {} lines parsed",
            lines.len()
        ));
    }
    Ok((lines, declared))
}

/// Projection of a model state onto the fixture tuple.
fn projection(state: &Model) -> String {
    let armed = u8::from(state.armed_schedule) | (u8::from(state.armed_finish) << 1);
    let pending = match state.phase {
        Phase::W1 => "first",
        Phase::W2 => "second",
        Phase::New | Phase::R1 | Phase::R2 | Phase::Done => "none",
    };
    let mut queue = String::new();
    for cmd in &state.queue {
        queue.push(match cmd {
            Cmd::Submit => 'U',
            Cmd::FireFirst => 'F',
            Cmd::FireSecond => 'S',
        });
    }
    if queue.is_empty() {
        queue.push('-');
    }
    format!("{:?} {pending} {queue} {armed}", state.phase)
}

fn model_class(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Accepted => "A",
        Outcome::Refused => "R",
        Outcome::InvalidTimerFire | Outcome::RunNotFound => "J",
        Outcome::Rejected(label) if label == "QueueFull" => "Q",
        Outcome::Rejected(_) => "X",
    }
}

/// Forward direction: each fixture line against the model states that share its
/// source projection and action. A line agrees when every such state gives the
/// fixture's outcome class and target projection. Returns (agreeing, unmatched,
/// non-agreeing canonical lines).
fn compare_wait_recovery(
    lines: &[WaitRecoveryLine],
    transitions: &[(Model, Op, Outcome)],
) -> (usize, usize, Vec<String>) {
    let mut agree = 0usize;
    let mut unmatched = 0usize;
    let mut disagree = Vec::new();
    for line in lines {
        let matching: Vec<&(Model, Op, Outcome)> = transitions
            .iter()
            .filter(|(state, op, _)| *op == line.action && projection(state) == line.source)
            .collect();
        if matching.is_empty() {
            unmatched = unmatched.saturating_add(1);
            continue;
        }
        let all_agree = matching.iter().all(|(state, op, _)| {
            let (outcome, next) = state.step(*op, Variant::Reference);
            model_class(&outcome) == line.outcome && projection(&next) == line.target
        });
        if all_agree {
            agree = agree.saturating_add(1);
        } else {
            disagree.push(line.canonical());
        }
    }
    (agree, unmatched, disagree)
}

/// Reverse direction: a (source projection, action) the model takes from a
/// projection the fixture uses, with no fixture line for that pair.
fn reverse_gaps(
    lines: &[WaitRecoveryLine],
    transitions: &[(Model, Op, Outcome)],
) -> Vec<(String, &'static str)> {
    let sources: std::collections::BTreeSet<&str> =
        lines.iter().map(|line| line.source.as_str()).collect();
    let mut gaps = std::collections::BTreeSet::new();
    for (state, op, _) in transitions {
        let source = projection(state);
        if !sources.contains(source.as_str()) {
            continue;
        }
        let covered = lines
            .iter()
            .any(|line| line.action == *op && line.source == source);
        if !covered {
            gaps.insert((source, op.name()));
        }
    }
    gaps.into_iter().collect()
}

/// Minimal number of arm operations (capped at ARM_BOUND + 1) on any path from
/// the start state to a state with each projection.
fn min_arms_by_projection() -> std::collections::BTreeMap<String, u8> {
    let cap = ARM_BOUND.saturating_add(1);
    let mut min_arms: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    let mut frontier = std::collections::VecDeque::new();
    seen.insert((Model::start(), 0u8));
    frontier.push_back((Model::start(), 0u8));
    while let Some((state, arms)) = frontier.pop_front() {
        let entry = min_arms.entry(projection(&state)).or_insert(arms);
        *entry = (*entry).min(arms);
        for op in ALL_OPS {
            let (_, next) = state.step(op, Variant::Reference);
            let next_arms = if matches!(op, Op::ArmRefusal | Op::ArmFinishRefusal) {
                arms.saturating_add(1).min(cap)
            } else {
                arms
            };
            if seen.insert((next.clone(), next_arms)) {
                frontier.push_back((next, next_arms));
            }
        }
    }
    min_arms
}

#[test]
fn wait_sim_dst_agrees_with_wait_recovery_model() -> TestCaseResult {
    let (lines, declared) =
        parse_wait_recovery(WAIT_RECOVERY_FIXTURE).map_err(TestCaseError::fail)?;
    prop_assert_eq!(declared, WAIT_RECOVERY_TRANSITIONS);
    prop_assert_eq!(lines.len(), WAIT_RECOVERY_TRANSITIONS);

    let reachable = enumerate_reachable();
    let mut transitions: Vec<(Model, Op, Outcome)> = reachable.transitions.into_iter().collect();
    transitions.sort_by_key(|(state, op, _)| (format!("{state:?}"), op.name()));
    let (agree, unmatched, disagree) = compare_wait_recovery(&lines, &transitions);
    prop_assert_eq!(agree, WAIT_RECOVERY_AGREE);
    prop_assert_eq!(unmatched, WAIT_RECOVERY_UNMATCHED);
    prop_assert_eq!(&disagree, &Vec::<String>::new());
    prop_assert_eq!(agree + unmatched + disagree.len(), lines.len());

    // Reverse direction. Every gap must be an arm refusal from a source that
    // already needs ARM_BOUND arms, so one more arm would exceed the fixture bound.
    let arms = min_arms_by_projection();
    let gaps = reverse_gaps(&lines, &transitions);
    prop_assert_eq!(gaps.len(), WAIT_RECOVERY_REVERSE_GAPS);
    for (source, action) in &gaps {
        prop_assert!(
            matches!(*action, "ArmRefusal" | "ArmFinishRefusal"),
            "gap {source} {action}"
        );
        prop_assert!(
            arms.get(source).is_some_and(|min| *min >= ARM_BOUND),
            "gap {source} {action}"
        );
    }

    // Model projections the fixture never lists. Each needs more than ARM_BOUND arms.
    let sources: std::collections::BTreeSet<String> =
        lines.iter().map(|line| line.source.clone()).collect();
    let unreached: Vec<String> = transitions
        .iter()
        .map(|(state, _, _)| projection(state))
        .collect::<std::collections::BTreeSet<String>>()
        .into_iter()
        .filter(|projection| !sources.contains(projection))
        .collect();
    prop_assert_eq!(unreached.len(), WAIT_RECOVERY_UNREACHED);
    for projection in &unreached {
        prop_assert!(
            arms.get(projection).is_some_and(|min| *min > ARM_BOUND),
            "unreached {projection}"
        );
    }
    Ok(())
}
