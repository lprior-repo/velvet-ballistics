use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;
use vb_core::ConstValue;
use vb_storage::{EventSeq, derive_lifecycle_state_from_events};
use velvet_ballistics_workspace_tests::ensure;
use velvet_ballistics_workspace_tests::replay_exact::{
    self, NETWORK_ACTION_BINDINGS, Observation, StepRecord,
};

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
    Send(u8),
    Receive(u8),
    Apply(String, Vec<JournalEvent>),
    Reply(String),
    Ack(Vec<u8>),
    Timeout,
    WriteRefused(Box<JournalEvent>, Vec<JournalEvent>),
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
            Self::Timeout => ("Timeout", "None"),
            Self::Send(r) => ("Send", name(*r)?),
            Self::Receive(r) => ("Receive", name(*r)?),
            Self::Apply(outcome, _) => ("Apply", outcome),
            Self::WriteRefused(..) => ("Apply", "WriteFailure"),
            Self::Reply(outcome) => ("Reply", outcome),
            Self::Ack(payload) => ("Ack", std::str::from_utf8(payload)?),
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
            Self::Timeout => "network.timeout",
            Self::Send(_) => "network.send",
            Self::Receive(_) => "network.receive",
            Self::Apply(..) => "network.apply",
            Self::WriteRefused(..) => "network.apply",
            Self::Reply(_) => "network.reply",
            Self::Ack(_) => "network.ack",
        }
    }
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

fn model_apply(request: &str, outcome: &str) -> Result<Vec<String>> {
    let append = match request {
        "Answer" => "AppendRunAnswered",
        "Cancel" => "AppendRunCancelled",
        _ => return Err("unknown model request".into()),
    };
    let mut effects = vec![format!("journal.execute:{request}")];
    match outcome {
        "Duplicate" | "Stale" => effects.push(format!("journal.decision:{outcome}")),
        "WriteFailure" => {
            effects.push(format!("journal.append:{append}"));
            effects.push(format!("journal.refuse:{append}"));
        }
        label if label == append => {
            effects.push(format!("journal.append:{append}"));
            effects.push(format!("journal.commit:{append}"));
            effects.push("journal.durable_state.changed".into());
        }
        _ => return Err("model append differs from request".into()),
    }
    Ok(effects)
}

fn model_effects(op: &str, detail: &str) -> Result<Vec<String>> {
    let effect = match op {
        "Partition" => "network.partition".to_owned(),
        "Repair" => "network.repair".to_owned(),
        "Hold" => "network.hold".to_owned(),
        "Release" => "network.release".to_owned(),
        "BlockReply" => "network.block_reply".to_owned(),
        "HealReply" => "network.heal_reply".to_owned(),
        "Timeout" => "timer.timeout".to_owned(),
        "Send" => format!("network.send:{detail}"),
        "Receive" => format!("network.receive:{detail}"),

        "Reply" => format!("network.reply:{detail}"),
        "Ack" => format!("network.ack:{detail}"),
        "Reopen" => "journal.reopen".to_owned(),
        _ => return Err("unknown lifecycle model effect".into()),
    };
    Ok(vec![effect])
}

fn observed_effects(event: &Event, detail: &str, apply: Vec<String>) -> Vec<String> {
    let effect = match event {
        Event::Partition => "network.partition".to_owned(),
        Event::Repair => "network.repair".to_owned(),
        Event::Hold => "network.hold".to_owned(),
        Event::Release => "network.release".to_owned(),
        Event::BlockReply => "network.block_reply".to_owned(),
        Event::HealReply => "network.heal_reply".to_owned(),
        Event::Timeout => "timer.timeout".to_owned(),
        Event::Send(_) => format!("network.send:{detail}"),
        Event::Receive(_) => format!("network.receive:{detail}"),
        Event::Apply(..) | Event::WriteRefused(..) => return apply,
        Event::Reply(_) => format!("network.reply:{detail}"),
        Event::Ack(_) => format!("network.ack:{detail}"),
    };
    vec![effect]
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

fn observed_io_completions(event: &Event) -> Vec<String> {
    match event {
        Event::Send(_) | Event::Reply(_) => vec!["udp.send_to.completed".into()],
        Event::Receive(_) | Event::Ack(_) => vec!["udp.recv_from.completed".into()],
        Event::Apply(outcome, _) if outcome.starts_with("AppendRun") => {
            vec!["journal.append_strict.completed".into()]
        }
        Event::WriteRefused(..) => vec!["journal.append_strict.refused".into()],
        Event::Timeout => vec!["timer.timeout.elapsed".into()],

        _ => Vec::new(),
    }
}

fn durable_outcome<'a>(op: &str, detail: &'a str) -> &'a str {
    if op == "Apply" { detail } else { "None" }
}

struct ModelRow<'a> {
    op: &'a str,
    detail: &'a str,
    before: &'a str,
    after: &'a str,
}

fn model_row(scenario: &str, ordinal: u64) -> Result<ModelRow<'_>> {
    let event = format!("E{ordinal}");
    MODEL
        .lines()
        .find_map(|line| {
            let mut fields = line.split('\t');
            (fields.next() == Some(scenario) && fields.next() == Some(event.as_str()))
                .then(|| {
                    Some(ModelRow {
                        op: fields.next()?,
                        detail: fields.next()?,
                        before: fields.next()?,
                        after: fields.next()?,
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
            Event::Send(_) => {
                self.sent = (self.link != "Down").then(|| detail.to_owned());
            }
            Event::Receive(_) => {
                if self.sent.as_deref() != Some(detail) {
                    return Err("observed receive differs from pending send".into());
                }
                self.request = self.sent.take();
            }
            Event::Apply(..) | Event::WriteRefused(..) => {
                self.request = None;
                self.result = Some(detail.to_owned());
            }
            Event::Reply(_) => {
                if self.result.as_deref() != Some(detail) {
                    return Err("observed reply differs from planned result".into());
                }
                self.ack = (self.link != "NoReply").then(|| detail.to_owned());
                self.result = None;
            }
            Event::Ack(_) => {
                if self.ack.as_deref() != Some(detail) {
                    return Err("observed acknowledgement differs from reply".into());
                }
                self.ack = None;
            }
            Event::Timeout => {}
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

fn make_step(observation: Observation<'_>) -> Result<StepRecord> {
    replay_exact::record_step(NETWORK_ACTION_BINDINGS, observation).map_err(Into::into)
}

#[derive(Serialize, Deserialize)]
pub(super) struct Archive {
    seed: u64,
    winner: u8,
    pub(super) initial: Vec<JournalEvent>,
    timeline: Vec<(Duration, Event)>,
    pub(super) reopened: Vec<JournalEvent>,
    steps: Vec<StepRecord>,
    #[serde(skip)]
    pub(super) live_effects: Vec<Vec<String>>,
}

impl Archive {
    pub(super) fn new(winner: u8, artifact: &AcceptedArtifact) -> Self {
        Self {
            seed: SEED,
            winner,
            initial: authority::history(RUN, artifact),
            timeline: Vec::with_capacity(24),
            reopened: Vec::new(),
            live_effects: Vec::new(),
            steps: Vec::with_capacity(25),
        }
    }

    pub(super) fn record(&mut self, event: Event) -> Duration {
        let at = turmoil::elapsed();
        self.timeline.push((at, event));
        at
    }

    pub(super) fn write_refused(&self) -> bool {
        matches!(self.timeline.get(10), Some((_, Event::WriteRefused(..))))
    }

    // Emit only replay-checked steps, not a second projection of the fixture.
    // The dedicated TLC comparison runs this test with --nocapture.
    pub(super) fn print_network_effects(&self) -> Result {
        let winner = name(self.winner)?;
        let suffix = if self.write_refused() { "Refused" } else { "" };
        for step in &self.steps {
            let op = match step.action_id.as_str() {
                "network.apply" => "Apply",
                "network.reopen" => "Reopen",
                _ => continue,
            };
            let effects = step.ordered_effects.join("|");
            println!(
                "\nNetworkFX {winner}{suffix} E{} {op} {effects}",
                step.order
            );
        }
        Ok(())
    }

    pub(super) fn record_steps(&mut self) -> Result {
        let (expected, actual) = self.build_step_records()?;
        replay_exact::compare(TLA_MODEL, NETWORK_ACTION_BINDINGS, &expected, &actual)
            .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
        let applies = actual.iter().filter(|s| s.action_id == "network.apply");
        if !applies.map(|s| &s.ordered_effects).eq(&self.live_effects) {
            return Err("live journal effects differ from replay".into());
        }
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
            let mut apply = Vec::new();
            match event {
                Event::Send(_) => {
                    waiting = *at;
                    pending_ack = None;
                }
                Event::BlockReply => waiting = *at,
                Event::Timeout if at.saturating_sub(waiting) < DELAY => {
                    return Err(format!("premature timeout at E{ordinal}").into());
                }
                Event::Ack(_) if at.saturating_sub(waiting) >= DELAY => {
                    return Err(format!("late ack at E{ordinal}").into());
                }
                Event::Receive(r) => request = Some((*r, *at)),
                Event::Apply(_, durable) | Event::WriteRefused(_, durable) => {
                    let (r, received) = request.take().ok_or("apply without receive")?;
                    if pending_reply.is_some() {
                        return Err(format!("second effect before reply at E{ordinal}").into());
                    }
                    apply.push(format!("journal.execute:{}", name(r)?));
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
                            let kind = effect(&row)?;
                            apply.push(format!("journal.append:{kind}"));
                            // A later cancel is a separate transition after a
                            // successful answer, not a second Ask resolution.
                            let seq =
                                EventSeq::new(if first == "Answer" && r == b'C' { 4 } else { 3 });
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
                                (Event::Apply(..), Ok(committed)) if row == committed => {
                                    apply.push(format!("journal.commit:{kind}"));
                                    apply.push("journal.durable_state.changed".into());
                                    history.push(row);
                                    kind
                                }
                                (
                                    Event::WriteRefused(observed, _),
                                    Err(CoreError::JournalWriteFailure {
                                        bead_id: Some(RUN),
                                        timestamp,
                                        ..
                                    }),
                                ) if timestamp == now && observed.as_ref() == &row => {
                                    apply.push(format!("journal.refuse:{kind}"));
                                    "WriteFailure"
                                }
                                _ => {
                                    return Err(
                                        format!("wrong append outcome at E{ordinal}").into()
                                    );
                                }
                            }
                        }
                        (None, Err(error)) => {
                            let decision = refusal(error)?;
                            apply.push(format!("journal.decision:{decision}"));
                            decision
                        }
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
            let expected_effects = if row.op == "Apply" {
                model_apply(
                    model_net
                        .request
                        .as_deref()
                        .ok_or("missing model request")?,
                    row.detail,
                )?
            } else {
                model_effects(row.op, row.detail)?
            };
            model_net.apply_model(row.op, row.detail)?;
            observed_net.apply_observed(event, detail)?;
            let after = derive_lifecycle_state_from_events(&history);
            let after_label = format!("{after:?}");
            let projected =
                format!("{scenario}\tE{ordinal}\t{op}\t{detail}\t{before_label}\t{after_label}");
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
            expected_steps.push(make_step(Observation {
                order,
                action_id: model_action_id(row.op)?,
                pre_state: &model_pre,
                post_state: &model_post,
                ordered_effects: expected_effects,
                durable_outcome: durable_outcome(row.op, row.detail),
                virtual_time: *at,
                rng_seed: self.seed,
                inputs: &input,
                io_completions: model_io_completions(row.op, row.detail),
            })?);
            actual_steps.push(make_step(Observation {
                order,
                action_id: event.action_id(),
                pre_state: &observed_pre,
                post_state: &observed_post,
                ordered_effects: observed_effects(event, detail, apply),
                durable_outcome: durable_outcome(op, detail),
                virtual_time: *at,
                rng_seed: self.seed,
                inputs: &input,
                io_completions: observed_io_completions(event),
            })?);
            previous = *at;
        }
        let final_state = derive_lifecycle_state_from_events(&history);
        let final_label = format!("{final_state:?}");
        let reopen_order = u64::try_from(self.timeline.len())?
            .checked_add(1)
            .ok_or("network order overflow")?;
        let row = model_row(scenario, reopen_order)?;
        let reopened =
            format!("{scenario}\tE{reopen_order}\tReopen\tNone\t{final_label}\t{final_label}");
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
        let observed_reopen_pre = state_bytes(
            first,
            reopen_order,
            &final_label,
            &observed_net,
            refuse_first,
        )?;
        model_net.apply_model(row.op, row.detail)?;
        let reopen_next = reopen_order
            .checked_add(1)
            .ok_or("network order overflow")?;
        let reopen_post = state_bytes(first, reopen_next, row.after, &model_net, refuse_first)?;
        if row.after != final_label {
            return Err("durable state differs after reopen".into());
        }
        let observed_reopen_post = state_bytes(
            first,
            reopen_next,
            &final_label,
            &observed_net,
            refuse_first,
        )?;
        let input = step_input(row.op, row.detail);
        let reopen_at = previous;
        expected_steps.push(make_step(Observation {
            order: reopen_order,
            action_id: model_action_id(row.op)?,
            pre_state: &reopen_pre,
            post_state: &reopen_post,
            ordered_effects: model_effects(row.op, row.detail)?,
            durable_outcome: durable_outcome(row.op, row.detail),
            virtual_time: reopen_at,
            rng_seed: self.seed,
            inputs: &input,
            io_completions: model_io_completions(row.op, row.detail),
        })?);
        actual_steps.push(make_step(Observation {
            order: reopen_order,
            action_id: "network.reopen",
            pre_state: &observed_reopen_pre,
            post_state: &observed_reopen_post,
            ordered_effects: model_effects(row.op, row.detail)?,
            durable_outcome: durable_outcome(row.op, row.detail),
            virtual_time: reopen_at,
            rng_seed: self.seed,
            inputs: &input,
            io_completions: model_io_completions(row.op, row.detail),
        })?);
        Ok((expected_steps, actual_steps))
    }

    pub(super) fn mutation_controls(&mut self) -> Result {
        let Some((_, Event::Apply(_, durable))) = self.timeline.get_mut(16) else {
            return Err("missing retry decision".into());
        };
        let committed = durable.pop().ok_or("missing commit")?;
        ensure!(
            self.check().is_err(),
            "lost durable row masked by later reopen"
        )?;
        let Some((_, Event::Apply(_, durable))) = self.timeline.get_mut(16) else {
            return Err("missing retry decision".into());
        };
        durable.push(committed);
        self.check()?;
        let Some((_, Event::Apply(outcome, _))) = self.timeline.get_mut(16) else {
            return Err("missing retry result".into());
        };
        let expected = std::mem::replace(outcome, "Stale".into());
        ensure!(
            self.check().is_err(),
            "changed retry acknowledgement accepted"
        )?;
        let Some((_, Event::Apply(outcome, _))) = self.timeline.get_mut(16) else {
            return Err("missing retry result".into());
        };
        *outcome = expected;
        self.check()?;
        let [.., (_, reply), (_, ack)] = self.timeline.as_mut_slice() else {
            return Err("missing reply and ack".into());
        };
        std::mem::swap(reply, ack);
        ensure!(
            self.check().is_err(),
            "ack before reply with unchanged durability"
        )?;
        Ok(())
    }
}

pub(super) fn replay(bytes: &[u8]) -> Result<Archive> {
    let (trace, tail) = postcard::take_from_bytes::<Archive>(bytes)?;
    if !tail.is_empty() {
        return Err("trailing trace data".into());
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
    let dir = std::env::var_os("VB_DST_ARTIFACT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&dir)?;
    let mut file = tempfile::Builder::new()
        .prefix("lifecycle-")
        .suffix(".trace")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    Ok(file.keep()?.1)
}

#[test]
fn persisted_network_requires_correlated_effects_and_nonempty_steps() -> Result {
    let mut archive = campaign(b'A', b'C', false)?;
    let step = archive.steps.get_mut(10).ok_or("missing answer")?;
    try_assert_eq!(
        step.ordered_effects.as_slice(),
        [
            "journal.execute:Answer",
            "journal.append:AppendRunAnswered",
            "journal.commit:AppendRunAnswered",
            "journal.durable_state.changed"
        ]
    )?;
    step.ordered_effects.swap(1, 2);
    ensure!(replay(&postcard::to_allocvec(&archive)?).is_err())?;
    archive.steps.clear();
    ensure!(replay(&postcard::to_allocvec(&archive)?).is_err())?;
    Ok(())
}

#[test]
fn persisted_reopen_cannot_cross_binding_generations() -> Result {
    let mut archive = campaign(b'C', b'A', true)?;
    let refused = archive.steps.get(10).ok_or("missing refusal")?;
    try_assert_eq!(
        refused.ordered_effects.as_slice(),
        [
            "journal.execute:Cancel",
            "journal.append:AppendRunCancelled",
            "journal.refuse:AppendRunCancelled"
        ]
    )?;
    let stale = archive.steps.get(21).ok_or("missing stale decision")?;
    try_assert_eq!(
        stale.ordered_effects.as_slice(),
        ["journal.execute:Answer", "journal.decision:Stale"]
    )?;
    let mut old = NETWORK_ACTION_BINDINGS.to_vec();
    let reopen = old
        .iter_mut()
        .find(|b| b.action_id == "network.reopen")
        .ok_or("missing binding")?;
    reopen.tla_action = "Advance";
    let current = archive.steps.clone();
    let last = archive.steps.last_mut().ok_or("missing reopen")?;
    try_assert_eq!(last.tla_action.as_str(), "Reopen")?;
    last.tla_action = "Advance".into();
    replay_exact::compare(TLA_MODEL, &old, &archive.steps, &archive.steps)?;
    for (bindings, expected, actual) in [
        (NETWORK_ACTION_BINDINGS, &current, &archive.steps),
        (&old, &archive.steps, &current),
    ] {
        let error = replay_exact::compare(TLA_MODEL, bindings, expected, actual)
            .err()
            .ok_or("accepted stale binding")?;
        ensure!(error.contains("TLA+ action mapping differs at step 25 for network.reopen"))?;
    }
    ensure!(replay(&postcard::to_allocvec(&archive)?).is_err())?;
    Ok(())
}

#[test]
fn recording_rejects_ambiguous_reopen_in_either_order() -> Result {
    use replay_exact::ActionBinding;
    for actions in [["Advance", "Reopen"], ["Reopen", "Advance"]] {
        let bindings = actions.map(|tla_action| ActionBinding {
            action_id: "network.reopen",
            tla_action,
        });
        let seen = Observation {
            order: 25,
            action_id: "network.reopen",
            pre_state: b"Cancelled",
            post_state: b"Cancelled",
            ordered_effects: vec!["journal.reopen".into()],
            durable_outcome: "None",
            virtual_time: DELAY,
            rng_seed: SEED,
            inputs: b"Reopen",
            io_completions: vec!["fjall.reopen.completed".into()],
        };
        let expected = "duplicate replay action binding: network.reopen".to_owned();
        try_assert_eq!(
            replay_exact::check_bindings(TLA_MODEL, &bindings),
            Err(expected.clone())
        )?;
        try_assert_eq!(replay_exact::record_step(&bindings, seen), Err(expected))?;
    }
    Ok(())
}

// TLC rows are sorted lexically (E10 precedes E2). Match the declared Plan
// by numeric position, consuming each scenario/ordinal exactly once.
fn check_network_plan(tla: &str, rows: &str) -> Result {
    let (_, body) = tla.split_once("\nPlan ==").ok_or("missing network Plan")?;
    let (actions, _) = body
        .trim_start()
        .strip_prefix("<<")
        .and_then(|s| s.split_once(">>"))
        .ok_or("expected a literal network Plan sequence")?;
    let mut remaining = std::collections::BTreeMap::new();
    for (ordinal, item) in (1..).zip(actions.split(',')) {
        let action = item
            .trim()
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .ok_or("expected a quoted network action")?;
        for scenario in ["Answer", "AnswerRefused", "Cancel", "CancelRefused"] {
            remaining.insert(format!("{scenario}\tE{ordinal}"), action);
        }
    }
    for line in rows.lines() {
        let fields: [&str; 6] = line
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "expected six network fields")?;
        let [scenario, event, action, ..] = fields;
        let key = format!("{scenario}\t{event}");
        let expected = remaining
            .remove(&key)
            .ok_or_else(|| format!("duplicate or unexpected network row {key}"))?;
        if action != expected {
            return Err(format!("{key}: Plan requires {expected}, fixture has {action}").into());
        }
    }
    if let Some((key, _)) = remaining.first_key_value() {
        return Err(format!("missing network row {key}").into());
    }
    Ok(())
}

#[test]
fn network_plan_matches_each_scenario_exactly_once() -> Result {
    check_network_plan(TLA_MODEL, MODEL)?;
    let swapped = TLA_MODEL.replacen("\"Apply\", \"Reply\"", "\"Reply\", \"Apply\"", 1);
    ensure!(check_network_plan(&swapped, MODEL).is_err())?;
    let mut rows = MODEL.lines();
    let first = rows.next().ok_or("empty network fixture")?;
    let tail = rows.collect::<Vec<_>>().join("\n");
    ensure!(check_network_plan(TLA_MODEL, &tail).is_err())?;
    let duplicate = format!("{first}\n{tail}\n{first}");
    ensure!(check_network_plan(TLA_MODEL, &duplicate).is_err())?;
    Ok(())
}
