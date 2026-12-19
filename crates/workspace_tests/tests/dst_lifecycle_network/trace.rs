use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;
use vb_core::ConstValue;
use vb_storage::{EventSeq, derive_lifecycle_state_from_events};
#[path = "../../src/bin/dst/replay_exact.rs"]
mod replay_exact;
use replay_exact::{NETWORK_ACTION_BINDINGS, StepRecord};

const MODEL: &str = include_str!("../fixtures/lifecycle_network.tsv");
const TLA_MODEL: &str = include_str!("../../../../specs/tla/LifecycleNetwork.tla");
const LIMIT: u64 = 64 * 1024;
pub(super) type Log = Rc<RefCell<Archive>>;

#[derive(Serialize, Deserialize)]
pub(super) enum Event {
    Partition,
    Repair,
    Hold,
    Release,
    BlockReply,
    HealReply,
    Send {
        payload: Vec<u8>,
        completed: usize,
    },
    Receive {
        payload: Vec<u8>,
        completed: usize,
    },
    Apply {
        request: u8,
        outcome: String,
        attempted: Option<JournalEvent>,
        append_io: Option<String>,
        durable: Vec<JournalEvent>,
        ordered_effects: Vec<String>,
    },
    Reply {
        payload: Vec<u8>,
        completed: usize,
    },
    Ack {
        payload: Vec<u8>,
        completed: usize,
    },
    Timeout {
        started_at: Duration,
        elapsed: Duration,
    },
    Reopen {
        at: Duration,
        durable: Vec<JournalEvent>,
    },
}

impl Event {
    fn projection(&self) -> Result<(&str, &str)> {
        Ok(match self {
            Self::Partition => ("Partition", "None"),
            Self::Repair => ("Repair", "None"),
            Self::Hold => ("Hold", "None"),
            Self::Release => ("Release", "None"),
            Self::BlockReply => ("BlockReply", "None"),
            Self::HealReply => ("HealReply", "None"),
            Self::Timeout { .. } => ("Timeout", "None"),
            Self::Reopen { .. } => ("Reopen", "None"),
            Self::Send { payload, .. } => ("Send", name(request(payload)?)?),
            Self::Receive { payload, .. } => ("Receive", name(request(payload)?)?),
            Self::Apply { outcome, .. } => ("Apply", outcome),
            Self::Reply { payload, .. } => ("Reply", std::str::from_utf8(payload)?),
            Self::Ack { payload, .. } => ("Ack", std::str::from_utf8(payload)?),
        })
    }

    fn action_id(&self) -> &'static str {
        match self {
            Self::Partition => "network.partition",
            Self::Repair => "network.repair",
            Self::Hold => "network.hold",
            Self::Release => "network.release",
            Self::BlockReply => "network.block_reply",
            Self::HealReply => "network.heal_reply",
            Self::Timeout { .. } => "network.timeout",
            Self::Reopen { .. } => "network.reopen",
            Self::Send { .. } => "network.send",
            Self::Receive { .. } => "network.receive",
            Self::Apply { .. } => "network.apply",
            Self::Reply { .. } => "network.reply",
            Self::Ack { .. } => "network.ack",
        }
    }
}

fn request(payload: &[u8]) -> Result<u8> {
    let [request] = payload else {
        return Err("invalid lifecycle request payload".into());
    };
    name(*request)?;
    Ok(*request)
}

fn model_action_id(op: &str) -> Result<&'static str> {
    Ok(match op {
        "Partition" => "network.partition",
        "Repair" => "network.repair",
        "Hold" => "network.hold",
        "Release" => "network.release",
        "BlockReply" => "network.block_reply",
        "HealReply" => "network.heal_reply",
        "Timeout" => "network.timeout",
        "Send" => "network.send",
        "Receive" => "network.receive",
        "Apply" => "network.apply",
        "Reply" => "network.reply",
        "Ack" => "network.ack",
        "Reopen" => "network.reopen",
        _ => return Err("unknown lifecycle model action".into()),
    })
}

fn effects(values: &str) -> Result<Vec<String>> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    Ok(values.split('|').map(str::to_owned).collect())
}

fn observed_effects(event: &Event) -> Result<Vec<String>> {
    let effects = match event {
        Event::Partition => vec!["network.partition".into()],
        Event::Repair => vec!["network.repair".into()],
        Event::Hold => vec!["network.hold".into()],
        Event::Release => vec!["network.release".into()],
        Event::BlockReply => vec!["network.block_reply".into()],
        Event::HealReply => vec!["network.heal_reply".into()],
        Event::Timeout { .. } => vec!["timer.timeout".into()],
        Event::Send { payload, .. } => {
            vec![format!("network.send:{}", name(request(payload)?)?)]
        }
        Event::Receive { payload, .. } => {
            vec![format!("network.receive:{}", name(request(payload)?)?)]
        }
        Event::Apply { ordered_effects, .. } => {
            if ordered_effects.is_empty() {
                return Err("journal transition has no observed effects".into());
            }
            ordered_effects.clone()
        }
        Event::Reply { payload, completed } => {
            if *completed != payload.len() {
                return Err("partial UDP reply send".into());
            }
            vec![format!("network.reply:{}", std::str::from_utf8(payload)?)]
        }
        Event::Ack { payload, completed } => {
            if *completed != payload.len() {
                return Err("UDP reply length differs from receive completion".into());
            }
            vec![format!("network.ack:{}", std::str::from_utf8(payload)?)]
        }
        Event::Reopen { .. } => vec!["journal.reopen".into()],
    };
    if effects.is_empty() {
        return Err("empty observed effect sequence".into());
    }
    Ok(effects)
}

fn model_io_completions(op: &str, detail: &str) -> Vec<String> {
    match op {
        "Send" | "Reply" => vec!["udp.send_to.completed".into()],
        "Receive" | "Ack" => vec!["udp.recv_from.completed".into()],
        "Apply" if detail.starts_with("AppendRun") => {
            vec!["journal.append_strict.completed".into()]
        }
        "Apply" if detail == "WriteFailure" => {
            vec!["journal.append_strict.refused".into()]
        }
        "Timeout" => vec!["timer.timeout.elapsed".into()],
        "Reopen" => vec!["fjall.reopen.completed".into()],
        _ => Vec::new(),
    }
}

fn observed_io_completions(event: &Event) -> Result<Vec<String>> {
    let completions = match event {
        Event::Send { payload, completed } | Event::Reply { payload, completed } => {
            if *completed != payload.len() {
                return Err("UDP send completion differs from payload length".into());
            }
            vec!["udp.send_to.completed".into()]
        }
        Event::Receive { payload, completed } | Event::Ack { payload, completed } => {
            if *completed != payload.len() {
                return Err("UDP receive completion differs from observed payload".into());
            }
            vec!["udp.recv_from.completed".into()]
        }
        Event::Apply { append_io, .. } => match append_io.as_deref() {
            Some("completed") => vec!["journal.append_strict.completed".into()],
            Some("refused") => vec!["journal.append_strict.refused".into()],
            None => Vec::new(),
            Some(other) => return Err(format!("invalid append I/O observation: {other}").into()),
        },
        Event::Timeout { .. } => vec!["timer.timeout.elapsed".into()],
        Event::Reopen { .. } => vec!["fjall.reopen.completed".into()],
        _ => Vec::new(),
    };
    Ok(completions)
}

fn durable_outcome<'a>(op: &str, detail: &'a str) -> &'a str {
    if op == "Apply" { detail } else { "None" }
}

struct ModelRow<'a> {
    op: &'a str,
    detail: &'a str,
    before: &'a str,
    after: &'a str,
    effects: &'a str,
}

fn model_row(scenario: &str, ordinal: u64) -> Result<ModelRow<'_>> {
    let event = format!("E{ordinal}");
    MODEL.lines()
        .find_map(|line| {
            let mut fields = line.split('\t');
            (fields.next() == Some(scenario) && fields.next() == Some(event.as_str()))
                .then(|| {
                    let op = fields.next()?;
                    let detail = fields.next()?;
                    let before = fields.next()?;
                    let after_effects = fields.next()?;
                    let (after, effects) = after_effects
                        .split_once('#')
                        .map_or((after_effects, ""), |(after, effects)| (after, effects));
                    Some(ModelRow {
                        op,
                        detail,
                        before,
                        after,
                        effects,
                    })
                })
                .flatten()
        })
        .ok_or_else(|| format!("missing TLA+ output for {scenario} E{ordinal}").into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct NetworkState {
    link: String,
    sent: Option<String>,
    request: Option<String>,
    result: Option<String>,
    ack: Option<String>,
}

impl Default for NetworkState {
    fn default() -> Self {
        Self {
            link: "Up".into(),
            sent: None,
            request: None,
            result: None,
            ack: None,
        }
    }
}

impl NetworkState {
    fn apply_model(&mut self, op: &str, detail: &str) -> Result {
        match op {
            "Partition" => self.link = "Down".into(),
            "Repair" | "Release" | "HealReply" => self.link = "Up".into(),
            "Hold" => self.link = "Held".into(),
            "BlockReply" => self.link = "NoReply".into(),
            "Send" => {
                self.sent = (self.link != "Down").then(|| detail.to_owned());
            }
            "Receive" => {
                if self.sent.as_deref() != Some(detail) {
                    return Err("TLA+ receive differs from pending send".into());
                }
                self.request = self.sent.take();
            }
            "Apply" => {
                self.request = None;
                self.result = Some(detail.to_owned());
            }
            "Reply" => {
                if self.result.as_deref() != Some(detail) {
                    return Err("TLA+ reply differs from planned result".into());
                }
                self.ack = (self.link != "NoReply").then(|| detail.to_owned());
                self.result = None;
            }
            "Ack" => {
                if self.ack.as_deref() != Some(detail) {
                    return Err("TLA+ acknowledgement differs from planned result".into());
                }
                self.ack = None;
            }
            "Timeout" | "Reopen" => {}
            _ => return Err("unknown TLA+ network transition".into()),
        }
        Ok(())
    }

    fn apply_observed(&mut self, event: &Event, detail: &str) -> Result {
        match event {
            Event::Partition => self.link = "Down".into(),
            Event::Repair | Event::Release | Event::HealReply => self.link = "Up".into(),
            Event::Hold => self.link = "Held".into(),
            Event::BlockReply => self.link = "NoReply".into(),
            Event::Send { payload, .. } => {
                let sent = name(request(payload)?)?;
                self.sent = (self.link != "Down").then(|| sent.to_owned());
            }
            Event::Receive { payload, .. } => {
                let received = name(request(payload)?)?;
                if self.sent.as_deref() != Some(received) || received != detail {
                    return Err("observed receive differs from pending send".into());
                }
                self.request = self.sent.take();
            }
            Event::Apply { outcome, .. } => {
                self.request = None;
                self.result = Some(outcome.clone());
            }
            Event::Reply { payload, .. } => {
                let reply = std::str::from_utf8(payload)?;
                if self.result.as_deref() != Some(reply) || reply != detail {
                    return Err("observed reply differs from planned result".into());
                }
                self.ack = (self.link != "NoReply").then(|| reply.to_owned());
                self.result = None;
            }
            Event::Ack { payload, .. } => {
                let ack = std::str::from_utf8(payload)?;
                if self.ack.as_deref() != Some(ack) || ack != detail {
                    return Err("observed acknowledgement differs from reply".into());
                }
                self.ack = None;
            }
            Event::Timeout { .. } | Event::Reopen { .. } => {}
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct StateDigestInput<'a> {
    winner: &'a str,
    pc: u64,
    durable: &'a str,
    net: &'a NetworkState,
    refuse_first: bool,
}

fn state_bytes(
    winner: &str,
    pc: u64,
    durable: &str,
    net: &NetworkState,
    refuse_first: bool,
) -> Result<Vec<u8>> {
    Ok(postcard::to_allocvec(&StateDigestInput {
        winner,
        pc,
        durable,
        net,
        refuse_first,
    })?)
}

fn step_input(op: &str, detail: &str) -> Vec<u8> {
    format!("{op}\t{detail}").into_bytes()
}

fn make_step(
    order: u64,
    action_id: &str,
    pre_state: &[u8],
    post_state: &[u8],
    effects: Vec<String>,
    durable_outcome: &str,
    at: Duration,
    seed: u64,
    input: &[u8],
    io_completions: Vec<String>,
) -> Result<StepRecord> {
    replay_exact::record_step(
        NETWORK_ACTION_BINDINGS,
        order,
        action_id,
        pre_state,
        post_state,
        effects,
        durable_outcome,
        at,
        seed,
        input,
        io_completions,
    )
    .map_err(Into::into)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Archive {
    seed: u64,
    winner: u8,
    pub(super) initial: Vec<JournalEvent>,
    timeline: Vec<(Duration, Event)>,
    steps: Vec<StepRecord>,
}

impl Archive {
    pub(super) fn new(winner: u8, artifact: &AcceptedArtifact) -> Self {
        Self {
            seed: SEED,
            winner,
            initial: authority::history(RUN, artifact),
            timeline: Vec::with_capacity(25),
            steps: Vec::with_capacity(25),
        }
    }

    pub(super) fn record(&mut self, event: Event) -> Result<Duration> {
        let at = turmoil::sim_elapsed().ok_or("network event has no virtual time")?;
        self.timeline.push((at, event));
        Ok(at)
    }

    pub(super) fn record_reopen(&mut self, at: Duration, durable: Vec<JournalEvent>) {
        self.timeline.push((at, Event::Reopen { at, durable }));
    }

    pub(super) fn write_refused(&self) -> bool {
        matches!(self.timeline.get(10), Some((_, Event::Apply { append_io: Some(result), .. })) if result == "refused")
    }

    pub(super) fn record_steps(&mut self) -> Result {
        let (expected, actual) = self.build_step_records()?;
        replay_exact::compare(TLA_MODEL, NETWORK_ACTION_BINDINGS, &expected, &actual)
            .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
        self.steps = actual;
        Ok(())
    }

    fn check(&self) -> Result {
        let (expected, actual) = self.build_step_records()?;
        if self.steps != actual {
            return Err("stored step records differ from lifecycle events".into());
        }
        replay_exact::compare(TLA_MODEL, NETWORK_ACTION_BINDINGS, &expected, &actual)
            .map_err(Into::into)
    }

    fn build_step_records(&self) -> Result<(Vec<StepRecord>, Vec<StepRecord>)> {
        replay_exact::check_bindings(TLA_MODEL, NETWORK_ACTION_BINDINGS)
            .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
        let artifact = authority::artifact()?;
        let mut history = authority::history(RUN, &artifact);
        if self.initial != history || self.seed != SEED {
            return Err("wrong lifecycle fixture or random seed".into());
        }
        let first = name(self.winner)?;
        let refuse_first = self.write_refused();
        let scenario = match (first, refuse_first) {
            ("Answer", true) => "AnswerRefused",
            ("Cancel", true) => "CancelRefused",
            (name, _) => name,
        };
        let mut previous = Duration::ZERO;
        let mut waiting = Duration::ZERO;
        let mut request = None;
        let mut pending_reply = None;
        let mut pending_ack = None;
        let mut event_log = Vec::new();
        let mut model_net = NetworkState::default();
        let mut observed_net = NetworkState::default();
        let mut expected_steps = Vec::with_capacity(25);
        let mut actual_steps = Vec::with_capacity(25);
        for (ordinal, (at, event)) in (1..).zip(&self.timeline) {
            let order = u64::try_from(ordinal)?;
            let row = model_row(scenario, order)?;
            let (op, detail) = event.projection()?;
            if row.op != op || row.detail != detail {
                return Err(format!("TLA+ action differs at E{ordinal}").into());
            }
            if *at < previous || *at > Duration::from_secs(1) {
                return Err(format!("invalid virtual time at E{ordinal}").into());
            }
            let before = derive_lifecycle_state_from_events(&history);
            let before_label = format!("{before:?}");
            let model_pre = state_bytes(first, order, row.before, &model_net, refuse_first)?;
            if row.before != before_label {
                return Err(format!("durable pre-state differs at E{ordinal}").into());
            }
            let observed_pre =
                state_bytes(first, order, &before_label, &observed_net, refuse_first)?;
            let mut observed_ordered_effects = None;
            match event {
            Event::Send { payload, completed } => {
                if *completed != payload.len() {
                    return Err("partial UDP request send".into());
                }
                event_log.push("network.send".into());
                waiting = *at;
                pending_ack = None;
            }
            Event::BlockReply => {
                event_log.push("network.block_reply".into());
                waiting = *at;
            }
            Event::Timeout(elapsed) => {
                if elapsed.is_zero() || at.saturating_sub(waiting) < *elapsed {
                    return Err(format!("premature timeout at E{ordinal}").into());
                }
                event_log.push("timer.timeout".into());
            }
            Event::Ack { .. } if at.saturating_sub(waiting) >= DELAY => {
                return Err(format!("late ack at E{ordinal}").into());
            }
            Event::Receive { payload, .. } => request = Some((request(payload)?, *at)),
            Event::Reopen { durable, .. } => {
                if *durable != history || order != 25 {
                    return Err(format!("reopen observation differs at E{ordinal}").into());
                }
            }
            Event::Apply { durable, .. } => {
                    let (r, received) = request.take().ok_or("apply without receive")?;
                    if pending_reply.is_some() {
                        return Err(format!("second effect before reply at E{ordinal}").into());
                    }
                    let now = clock(received)?;
                    let mut attempted = None;
                    let result = command(r, &artifact)?.execute(RUN, &history, now, |row| {
                        attempted = Some(row.clone());
                        if matches!(event, Event::WriteRefused(..)) {
                            Err(JournalError::WriteLockPoisoned)
                        } else {
                            Ok(())
                        }
                    });
                    let actual = match (attempted, result) {
                        (Some(row), result) => {
                            let seq = EventSeq::new(3);
                            let expected = if r == b'A' {
                                JournalEvent::RunAnswered {
                                    run: RUN,
                                    seq,
                                    slot_idx: authority::ANSWER_SLOT,
                                    timestamp: now,
                                    answer: ConstValue::I64(-42),
                                }
                            } else {
                                JournalEvent::RunCancelled {
                                    run: RUN,
                                    seq,
                                    attempt: 1,
                                    reason: None,
                                }
                            };
                            if row != expected {
                                return Err(
                                    format!("incorrect append at E{ordinal}: {row:?}").into()
                                );
                            }
                            match (event, result) {
                                (Event::Apply { .. }, Ok(committed)) if row == committed => {
                                    let kind = effect(&row)?;
                                    history.push(row);
                                    kind
                                }
                                (
                                    Event::Apply { attempted: Some(observed), .. },
                                    Err(CoreError::JournalWriteFailure {
                                        bead_id: Some(RUN),
                                        timestamp,
                                        ..
                                    }),
                                ) if timestamp == now && observed == &row => "WriteFailure",
                                _ => {
                                    return Err(
                                        format!("wrong append outcome at E{ordinal}").into()
                                    );
                                }
                            }
                        }
                        (None, Err(error)) => refusal(error)?,
                        (None, Ok(_)) => return Err("acknowledged without append".into()),
                    };
                    if received != *at || actual != detail || &history != durable {
                        return Err(
                            format!("effect or durable prefix mismatch at E{ordinal}").into()
                        );
                    }
                    pending_reply = Some(actual);
                }
                Event::Reply(outcome) => {
                    let expected = pending_reply.take().ok_or("reply before planned effect")?;
                    if expected != outcome {
                        return Err(format!("reply differs from plan at E{ordinal}").into());
                    }
                    pending_ack = Some(expected);
                }
                Event::Ack(payload) => {
                    let actual = std::str::from_utf8(payload)?;
                    let expected = pending_ack.take().ok_or("ack before reply")?;
                    if expected != actual {
                        return Err(format!("ack differs from reply at E{ordinal}").into());
                    }
                }
                _ => {}
            }
            model_net.apply_model(row.op, row.detail)?;
            observed_net.apply_observed(event, detail)?;
            let after = derive_lifecycle_state_from_events(&history);
            let after_label = format!("{after:?}");
            let projected = format!(
                "{scenario}\tE{ordinal}\t{op}\t{detail}\t{before_label}\t{after_label}"
            );
            if !MODEL.lines().any(|line| line == projected) {
                return Err(format!("unexpected network transition: {projected}").into());
            }
            let next_order = order.checked_add(1).ok_or("network order overflow")?;
            if row.after != after_label {
                return Err(format!("durable post-state differs at E{ordinal}").into());
            }
            let model_post = state_bytes(first, next_order, row.after, &model_net, refuse_first)?;
            let observed_post =
                state_bytes(first, next_order, &after_label, &observed_net, refuse_first)?;
            let input = step_input(row.op, row.detail);
            expected_steps.push(make_step(
                order,
                model_action_id(row.op)?,
                &model_pre,
                &model_post,
                model_effects(row.op, row.detail)?,
                durable_outcome(row.op, row.detail),
                *at,
                self.seed,
                &input,
                model_io_completions(row.op, row.detail),
            )?);
            actual_steps.push(make_step(
                order,
                event.action_id(),
                &observed_pre,
                &observed_post,
                observed_effects(event, detail),
                durable_outcome(op, detail),
                *at,
                self.seed,
                &input,
                observed_io_completions(event, detail),
            )?);
            previous = *at;
        }
        let final_state = derive_lifecycle_state_from_events(&history);
        let final_label = format!("{final_state:?}");
        let reopen_order = u64::try_from(self.timeline.len())?
            .checked_add(1)
            .ok_or("network order overflow")?;
        let row = model_row(scenario, reopen_order)?;
        let reopened = format!(
            "{scenario}\tE{reopen_order}\tReopen\tNone\t{final_label}\t{final_label}"
        );
        if self.timeline.len() != 24
            || self.reopened != history
            || row.op != "Reopen"
            || row.detail != "None"
            || row.before != final_label
            || row.after != final_label
            || !MODEL.lines().any(|line| line == reopened)
        {
            return Err("incomplete network trace or incorrect reopen".into());
        }
        let reopen_pre = state_bytes(first, reopen_order, row.before, &model_net, refuse_first)?;
        if row.before != final_label {
            return Err("durable state differs before reopen".into());
        }
        let observed_reopen_pre =
            state_bytes(first, reopen_order, &final_label, &observed_net, refuse_first)?;
        model_net.apply_model(row.op, row.detail)?;
        let reopen_next = reopen_order
            .checked_add(1)
            .ok_or("network order overflow")?;
        let reopen_post = state_bytes(first, reopen_next, row.after, &model_net, refuse_first)?;
        if row.after != final_label {
            return Err("durable state differs after reopen".into());
        }
        let observed_reopen_post =
            state_bytes(first, reopen_next, &final_label, &observed_net, refuse_first)?;
        let input = step_input(row.op, row.detail);
        let reopen_at = previous;
        expected_steps.push(make_step(
            reopen_order,
            model_action_id(row.op)?,
            &reopen_pre,
            &reopen_post,
            model_effects(row.op, row.detail)?,
            durable_outcome(row.op, row.detail),
            reopen_at,
            self.seed,
            &input,
            model_io_completions(row.op, row.detail),
        )?);
        actual_steps.push(make_step(
            reopen_order,
            "network.reopen",
            &observed_reopen_pre,
            &observed_reopen_post,
            model_effects(row.op, row.detail)?,
            durable_outcome(row.op, row.detail),
            reopen_at,
            self.seed,
            &input,
            model_io_completions(row.op, row.detail),
        )?);
        Ok((expected_steps, actual_steps))
    }

    pub(super) fn mutation_controls(&mut self) -> Result {
        let Some((_, Event::Apply(_, durable))) = self.timeline.get_mut(16) else {
            return Err("missing retry decision".into());
        };
        let committed = durable.pop().ok_or("missing commit")?;
        assert!(
            self.check().is_err(),
            "lost durable row masked by later reopen"
        );
        let Some((_, Event::Apply(_, durable))) = self.timeline.get_mut(16) else {
            return Err("missing retry decision".into());
        };
        durable.push(committed);
        self.check()?;
        let Some((_, Event::Apply(outcome, _))) = self.timeline.get_mut(16) else {
            return Err("missing retry result".into());
        };
        let expected = std::mem::replace(outcome, "Stale".into());
        assert!(
            self.check().is_err(),
            "changed retry acknowledgement accepted"
        );
        let Some((_, Event::Apply(outcome, _))) = self.timeline.get_mut(16) else {
            return Err("missing retry result".into());
        };
        *outcome = expected;
        self.check()?;
        let [.., (_, reply), (_, ack)] = self.timeline.as_mut_slice() else {
            return Err("missing reply and ack".into());
        };
        std::mem::swap(reply, ack);
        assert!(
            self.check().is_err(),
            "ack before reply with unchanged durability"
        );
        Ok(())
    }
}

pub(super) fn replay(bytes: &[u8]) -> Result<Archive> {
    let (mut trace, tail) = postcard::take_from_bytes::<Archive>(bytes)?;
    if !tail.is_empty() {
        return Err("trailing trace data".into());
    }
    if trace.steps.is_empty() {
        trace.record_steps()?;
    }
    trace.check()?;
    Ok(trace)
}

pub(super) fn read(path: &std::ffi::OsStr) -> Result<Archive> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len())? > LIMIT {
        return Err("network trace too large".into());
    }
    replay(&bytes)
}

pub(super) fn retain(bytes: &[u8]) -> Result<PathBuf> {
    let encoded = replay(bytes)
        .ok()
        .and_then(|archive| postcard::to_allocvec(&archive).ok())
        .filter(|archive| u64::try_from(archive.len()).is_ok_and(|length| length <= LIMIT));
    let retained = encoded.as_deref().unwrap_or(bytes);
    let dir = std::env::var_os("VB_DST_ARTIFACT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&dir)?;
    let mut file = tempfile::Builder::new()
        .prefix("lifecycle-")
        .suffix(".trace")
        .tempfile_in(dir)?;
    file.write_all(retained)?;
    Ok(file.keep()?.1)
}
