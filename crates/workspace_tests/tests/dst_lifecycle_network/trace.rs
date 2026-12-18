use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;
use vb_core::ConstValue;
use vb_storage::{EventSeq, derive_lifecycle_state_from_events};

const MODEL: &str = include_str!("../fixtures/lifecycle_network.tsv");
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
            Self::Reply(outcome) => ("Reply", outcome),
            Self::Ack(payload) => ("Ack", std::str::from_utf8(payload)?),
        })
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Archive {
    seed: u64,
    winner: u8,
    pub(super) initial: Vec<JournalEvent>,
    timeline: Vec<(Duration, Event)>,
    pub(super) reopened: Vec<JournalEvent>,
}

impl Archive {
    pub(super) fn new(winner: u8, artifact: &AcceptedArtifact) -> Self {
        Self {
            seed: SEED,
            winner,
            initial: authority::history(RUN, artifact),
            timeline: Vec::with_capacity(24),
            reopened: Vec::new(),
        }
    }

    pub(super) fn record(&mut self, event: Event) -> Duration {
        let at = turmoil::elapsed();
        self.timeline.push((at, event));
        at
    }

    fn check(&self) -> Result {
        let artifact = authority::artifact()?;
        let mut history = authority::history(RUN, &artifact);
        if self.initial != history || self.seed != SEED {
            return Err("wrong lifecycle fixture or random seed".into());
        }
        let winner = name(self.winner)?;
        let mut previous = Duration::ZERO;
        let mut waiting = Duration::ZERO;
        let mut request = None;
        for (ordinal, (at, event)) in (1..).zip(&self.timeline) {
            let (op, detail) = event.projection()?;
            if *at < previous || *at > Duration::from_secs(1) {
                return Err(format!("invalid virtual time at E{ordinal}").into());
            }
            let before = derive_lifecycle_state_from_events(&history);
            match event {
                Event::Send(_) | Event::BlockReply => waiting = *at,
                Event::Timeout if at.saturating_sub(waiting) < DELAY => {
                    return Err(format!("premature timeout at E{ordinal}").into());
                }
                Event::Ack(_) if at.saturating_sub(waiting) >= DELAY => {
                    return Err(format!("late ack at E{ordinal}").into());
                }
                Event::Receive(r) => request = Some((*r, *at)),
                Event::Apply(outcome, durable) => {
                    let (r, received) = request.take().ok_or("apply without receive")?;
                    let now = clock(received)?;
                    let result = command(r, &artifact)?.decide(RUN, &history, now);
                    let actual = match result {
                        Ok(event) => {
                            let kind = effect(&event)?;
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
                            if event != expected {
                                return Err(format!(
                                    "incorrect owner event at E{ordinal}: {event:?}"
                                )
                                .into());
                            }
                            history.push(event);
                            kind
                        }
                        Err(error) => refusal(error)?,
                    };
                    if received != *at || actual != outcome || &history != durable {
                        return Err(
                            format!("decision or durable prefix mismatch at E{ordinal}").into()
                        );
                    }
                }
                _ => {}
            }
            let after = derive_lifecycle_state_from_events(&history);
            let row = format!("{winner}\tE{ordinal}\t{op}\t{detail}\t{before:?}\t{after:?}");
            if !MODEL.lines().any(|line| line == row) {
                return Err(format!("unexpected network transition: {row}").into());
            }
            previous = *at;
        }
        let state = derive_lifecycle_state_from_events(&history);
        let end = format!("{winner}\tE25\tReopen\tNone\t{state:?}\t{state:?}");
        if self.timeline.len() != 24
            || self.reopened != history
            || !MODEL.lines().any(|line| line == end)
        {
            return Err("incomplete network trace or incorrect reopen".into());
        }
        Ok(())
    }

    pub(super) fn mutation_controls(&mut self) -> Result {
        let Some((_, Event::Apply(_, history))) = self.timeline.get_mut(16) else {
            return Err("missing duplicate decision".into());
        };
        let committed = history.pop().ok_or("missing commit")?;
        assert!(
            self.check().is_err(),
            "lost durable row masked by later reopen"
        );
        let Some((_, Event::Apply(_, history))) = self.timeline.get_mut(16) else {
            return Err("missing duplicate decision".into());
        };
        history.push(committed);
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
