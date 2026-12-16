// Compares the reference model with the TLC transition graph exported from
// specs/WaitRecovery.tla (crates/vb_runtime/tests/fixtures/wait_recovery.txt).
//
// The fixture shows only (phase, pending, queued deliveries, armed refusal). The
// model state is projected onto that tuple. For each fixture line, every reachable
// model state with the same source projection must take the same action to the
// same outcome class and the same target projection.

const WAIT_RECOVERY_FIXTURE: &str = include_str!("../../tests/fixtures/wait_recovery.txt");
const WAIT_RECOVERY_TRANSITIONS: usize = 195;

const CAT_HIDDEN_SUBMIT: &str =
    "P1 queued Submit has no fixture letter; model FIFO slot or dispatch differs";
const CAT_SUBMIT_FULL: &str =
    "S1 Submit into a full FIFO: model QueueFull, TLA Submit is a one-shot guard";
const CAT_NEW_TICK: &str =
    "N1 hidden Submit: unsubmitted New has no TLA Tick (Tick needs submitted); model no-op";
const CAT_REV_SUBMIT: &str =
    "V1 Submit: TLA guard ~submitted allows one Submit; model queues every Submit";
const CAT_REV_ARM: &str = "V2 Arm while armed: TLA guard armed=\"none\"; model sets the flag again";
const CAT_REV_FULL: &str =
    "V3 Fire at a full FIFO: TLA guard Len(queue)<QueueBound; model gives QueueFull";
const WAIT_RECOVERY_AGREE: usize = 141;
const WAIT_RECOVERY_UNMATCHED: usize = 0;
const WAIT_RECOVERY_DISAGREE: usize = 54;
const WAIT_RECOVERY_REVERSE: usize = 120;
const WAIT_RECOVERY_REVERSE_SUBMIT: usize = 42;
const WAIT_RECOVERY_REVERSE_ARM: usize = 60;
const WAIT_RECOVERY_REVERSE_FULL: usize = 18;
const CAT_IDLE_FIRE: &str =
    "C1 idle Tick in W1/W2 fires the due wait (drive_one_ready_run); TLA Drive is a no-op";
const CAT_REOPEN_RECOVERY: &str =
    "R1 Reopen in R1/R2 completes recovery; TLA Reopen leaves R1/R2 until a Tick";
const CAT_IDLE_REDRIVE: &str =
    "R2 idle Tick in R1/R2 re-drives in TLA (A3); model and production are no-ops";

/// Every non-agreeing fixture line with its reason category. The test fails if
/// any line changes category or the set changes.
const NON_AGREEING: &[(&str, &str)] = &[
    (
        "Done none - 0 Tick Accepted -> Done none - 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "Done none - 1 Tick Accepted -> Done none - 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "Done none - 2 Tick Accepted -> Done none - 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first - 0 FireFirst Accepted -> W1 first F 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first - 1 FireFirst Accepted -> W1 first F 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first - 2 FireFirst Accepted -> W1 first F 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first F 0 FireFirst Accepted -> W1 first FF 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first F 1 FireFirst Accepted -> W1 first FF 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first F 2 FireFirst Accepted -> W1 first FF 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first F 0 Tick Accepted -> W2 second - 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first F 1 Tick Refused -> R1 none - 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W1 first F 2 Tick Accepted -> W2 second - 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second - 0 FireSecond Accepted -> W2 second S 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second - 1 FireSecond Accepted -> W2 second S 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second - 2 FireSecond Accepted -> W2 second S 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second F 0 FireSecond Accepted -> W2 second FS 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second F 1 FireSecond Accepted -> W2 second FS 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second F 2 FireSecond Accepted -> W2 second FS 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second S 0 FireSecond Accepted -> W2 second SS 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second S 1 FireSecond Accepted -> W2 second SS 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second S 2 FireSecond Accepted -> W2 second SS 2",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second S 0 Tick Accepted -> Done none - 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second S 1 Tick Accepted -> Done none - 1",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "W2 second S 2 Tick Refused -> R2 none - 0",
        CAT_HIDDEN_SUBMIT,
    ),
    (
        "New none - 0 Submit Accepted -> New none - 0",
        CAT_SUBMIT_FULL,
    ),
    (
        "New none - 1 Submit Accepted -> New none - 1",
        CAT_SUBMIT_FULL,
    ),
    (
        "New none - 2 Submit Accepted -> New none - 2",
        CAT_SUBMIT_FULL,
    ),
    ("New none - 0 Tick Accepted -> W1 first - 0", CAT_NEW_TICK),
    ("New none - 1 Tick Accepted -> W1 first - 1", CAT_NEW_TICK),
    ("New none - 2 Tick Accepted -> W1 first - 2", CAT_NEW_TICK),
    ("W1 first - 0 Tick Accepted -> W1 first - 0", CAT_IDLE_FIRE),
    ("W1 first - 1 Tick Accepted -> W1 first - 1", CAT_IDLE_FIRE),
    ("W1 first - 2 Tick Accepted -> W1 first - 2", CAT_IDLE_FIRE),
    (
        "W2 second - 0 Tick Accepted -> W2 second - 0",
        CAT_IDLE_FIRE,
    ),
    (
        "W2 second - 1 Tick Accepted -> W2 second - 1",
        CAT_IDLE_FIRE,
    ),
    (
        "W2 second - 2 Tick Accepted -> W2 second - 2",
        CAT_IDLE_FIRE,
    ),
    (
        "R1 none - 0 Reopen Accepted -> R1 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R1 none - 1 Reopen Accepted -> R1 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R1 none - 2 Reopen Accepted -> R1 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R1 none F 0 Reopen Accepted -> R1 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R1 none F 1 Reopen Accepted -> R1 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R1 none F 2 Reopen Accepted -> R1 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R2 none - 0 Reopen Accepted -> R2 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R2 none - 1 Reopen Accepted -> R2 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R2 none - 2 Reopen Accepted -> R2 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R2 none S 0 Reopen Accepted -> R2 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R2 none S 1 Reopen Accepted -> R2 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R2 none S 2 Reopen Accepted -> R2 none - 0",
        CAT_REOPEN_RECOVERY,
    ),
    (
        "R1 none - 0 Tick Accepted -> W2 second - 0",
        CAT_IDLE_REDRIVE,
    ),
    ("R1 none - 1 Tick Refused -> R1 none - 0", CAT_IDLE_REDRIVE),
    (
        "R1 none - 2 Tick Accepted -> W2 second - 2",
        CAT_IDLE_REDRIVE,
    ),
    (
        "R2 none - 0 Tick Accepted -> Done none - 0",
        CAT_IDLE_REDRIVE,
    ),
    (
        "R2 none - 1 Tick Accepted -> Done none - 1",
        CAT_IDLE_REDRIVE,
    ),
    ("R2 none - 2 Tick Refused -> R2 none - 0", CAT_IDLE_REDRIVE),
];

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
        "Refused" => Ok("R"),
        "InvalidTimerFire" => Ok("J"),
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
        || (queue.len() <= 2 && queue.chars().all(|letter| letter == 'F' || letter == 'S'));
    if !letters_ok {
        return Err(format!("unknown queue {queue:?}"));
    }
    if !["0", "1", "2"].contains(armed) {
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

/// Projection of a model state onto the fixture tuple. Submit is invisible to
/// the fixture, so a queued Submit leaves no letter. A state with both refusals
/// armed has no fixture value and returns `None`.
fn projection(state: &Model) -> Option<String> {
    let armed = match (state.armed_schedule, state.armed_finish) {
        (false, false) => "0",
        (true, false) => "1",
        (false, true) => "2",
        (true, true) => return None,
    };
    let pending = match state.phase {
        Phase::W1 => "first",
        Phase::W2 => "second",
        Phase::New | Phase::R1 | Phase::R2 | Phase::Done => "none",
    };
    let mut queue = String::new();
    for cmd in &state.queue {
        match cmd {
            Cmd::FireFirst => queue.push('F'),
            Cmd::FireSecond => queue.push('S'),
            Cmd::Submit => {}
        }
    }
    if queue.is_empty() {
        queue.push('-');
    }
    Some(format!("{:?} {pending} {queue} {armed}", state.phase))
}

fn model_class(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Accepted => "A",
        Outcome::Refused => "R",
        Outcome::InvalidTimerFire | Outcome::RunNotFound => "J",
        Outcome::Rejected(_) => "X",
    }
}

/// Forward direction: each fixture line against the model states that share its
/// source projection. Returns (agreeing, unmatched, non-agreeing canonical lines).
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
            .filter(|(state, op, _)| {
                *op == line.action && projection(state).as_deref() == Some(line.source.as_str())
            })
            .collect();
        if matching.is_empty() {
            unmatched = unmatched.saturating_add(1);
            continue;
        }
        let all_agree = matching.iter().all(|(state, op, _)| {
            let (outcome, next) = state.step(*op, Variant::Reference);
            model_class(&outcome) == line.outcome
                && projection(&next).as_deref() == Some(line.target.as_str())
        });
        if all_agree {
            agree = agree.saturating_add(1);
        } else {
            disagree.push(line.canonical());
        }
    }
    (agree, unmatched, disagree)
}

/// Reverse direction: a (source projection, action) that the model takes from a
/// projection the fixture uses, with no fixture line for that pair. Returns each
/// pair with its category.
fn reverse_missing(
    lines: &[WaitRecoveryLine],
    transitions: &[(Model, Op, Outcome)],
) -> Vec<(String, &'static str)> {
    let sources: std::collections::BTreeSet<&str> =
        lines.iter().map(|line| line.source.as_str()).collect();
    let mut missing = std::collections::BTreeSet::new();
    for (state, op, _) in transitions {
        let Some(source) = projection(state) else {
            continue;
        };
        if !sources.contains(source.as_str()) {
            continue;
        }
        let covered = lines
            .iter()
            .any(|line| line.action == *op && line.source == source);
        if !covered {
            let category = match op {
                Op::Submit => CAT_REV_SUBMIT,
                Op::ArmRefusal | Op::ArmFinishRefusal => CAT_REV_ARM,
                Op::FireFirst | Op::FireSecond => CAT_REV_FULL,
                Op::Tick | Op::Reopen => "UNCATEGORIZED",
            };
            missing.insert((format!("{source} {}", op.name()), category));
        }
    }
    missing.into_iter().collect()
}

fn category_of(canonical: &str) -> &'static str {
    NON_AGREEING
        .iter()
        .find(|(line, _)| *line == canonical)
        .map_or("UNCATEGORIZED", |(_, category)| *category)
}

#[test]
fn wait_sim_dst_agrees_with_wait_recovery_model() -> TestCaseResult {
    let (lines, declared) =
        parse_wait_recovery(WAIT_RECOVERY_FIXTURE).map_err(TestCaseError::fail)?;
    prop_assert_eq!(declared, WAIT_RECOVERY_TRANSITIONS);
    prop_assert!(!lines.is_empty(), "fixture has no transition lines");
    let reachable = enumerate_reachable();
    let mut transitions: Vec<(Model, Op, Outcome)> = reachable.transitions.into_iter().collect();
    transitions.sort_by_key(|(state, op, _)| (format!("{state:?}"), op.name()));
    let (agree, unmatched, disagree) = compare_wait_recovery(&lines, &transitions);
    prop_assert_eq!(agree, WAIT_RECOVERY_AGREE);
    prop_assert_eq!(unmatched, WAIT_RECOVERY_UNMATCHED);
    prop_assert_eq!(disagree.len(), WAIT_RECOVERY_DISAGREE);
    prop_assert_eq!(agree + unmatched + disagree.len(), lines.len());
    let mut got: Vec<(String, String)> = disagree
        .iter()
        .map(|line| (line.clone(), category_of(line).to_owned()))
        .collect();
    let mut expected: Vec<(String, String)> = NON_AGREEING
        .iter()
        .map(|(line, category)| ((*line).to_owned(), (*category).to_owned()))
        .collect();
    got.sort();
    expected.sort();
    prop_assert_eq!(got, expected);

    let reverse = reverse_missing(&lines, &transitions);
    let count = |category: &str| reverse.iter().filter(|(_, c)| *c == category).count();
    prop_assert_eq!(reverse.len(), WAIT_RECOVERY_REVERSE);
    prop_assert_eq!(count(CAT_REV_SUBMIT), WAIT_RECOVERY_REVERSE_SUBMIT);
    prop_assert_eq!(count(CAT_REV_ARM), WAIT_RECOVERY_REVERSE_ARM);
    prop_assert_eq!(count(CAT_REV_FULL), WAIT_RECOVERY_REVERSE_FULL);
    Ok(())
}
