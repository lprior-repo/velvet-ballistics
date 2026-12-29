//! Deterministic, single-threaded schedules for an action producer, worker and warning consumer.
//! Each failure reports (seed, capacity, step, operation).
#![forbid(unsafe_code)]

#[path = "support/dst.rs"]
mod dst;

use std::sync::mpsc::{Receiver, TryRecvError};
use vb_core::action::ActionTicket;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_runtime::action_queue::{
    ActionQueueCapacity, ActionQueueError, BackpressureWarning,
    BackpressureWarningOutcome as Outcome, BoundedActionCompletionQueue,
};

#[derive(Clone, Copy, Debug)]
enum Op {
    Submit,
    Complete,
    Read,
    Disconnect,
}

fn schedule(capacity: usize, mut choose: impl FnMut(u32) -> u32) -> impl Iterator<Item = Op> {
    use Op::{Complete, Disconnect, Read, Submit};
    let random = (0..512).map(move |_| match choose(8) {
        0..=3 => Submit,
        4..=6 => Complete,
        _ => Read,
    });
    let fill = std::iter::repeat_n(Submit, capacity.saturating_add(1));
    let drain = std::iter::repeat_n(Complete, capacity.saturating_add(1));
    let read_all = std::iter::repeat_n(Read, capacity.saturating_add(1));
    // Saturate both FIFOs, free one warning slot and require delivery to resume.
    fill.clone()
        .chain((0..capacity).flat_map(|_| [Complete, Submit]))
        .chain([Read, Complete, Submit])
        .chain(read_all.clone())
        .chain(drain.clone())
        .chain(random)
        .chain(read_all)
        .chain([Disconnect])
        .chain(drain.clone())
        .chain(fill)
        .chain(drain)
}

fn ticket(seq: u64) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(seq),
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: u128::from(seq),
        capacity: 1,
        fencing_token: 0,
    }
}

// The model stores only sequence numbers and warning depths in insertion order.
struct Model {
    capacity: usize,
    pending: Vec<u64>,
    warnings: Option<Vec<usize>>,
}

fn take_first<T>(items: &mut Vec<T>) -> Option<T> {
    (!items.is_empty()).then(|| items.remove(0))
}

impl Model {
    fn submit(&mut self, seq: u64) -> (Result<(), ActionQueueError>, Outcome) {
        if self.pending.len() == self.capacity {
            let capacity = ActionQueueCapacity::new_unchecked(self.capacity);
            return (
                Err(ActionQueueError::QueueFull { capacity }),
                Outcome::NotSent,
            );
        }
        self.pending.push(seq);
        let depth = self.pending.len();
        // At least 80% occupied iff no more than one fifth of the slots remain.
        let outcome = if self.capacity.saturating_sub(depth) > self.capacity / 5 {
            Outcome::NotSent
        } else {
            match &mut self.warnings {
                None => Outcome::ChannelDisconnected,
                Some(items) if items.len() == self.capacity => Outcome::ChannelFull,
                Some(items) => {
                    items.push(depth);
                    Outcome::Delivered
                }
            }
        };
        (Ok(()), outcome)
    }

    fn read(&mut self) -> Result<BackpressureWarning, TryRecvError> {
        let depth = self
            .warnings
            .as_mut()
            .and_then(take_first)
            .ok_or(TryRecvError::Empty)?;
        Ok(BackpressureWarning {
            depth,
            capacity: self.capacity,
        })
    }
}

fn simulate(seed: u64, capacity: usize, choose: impl FnMut(u32) -> u32) {
    let result = BoundedActionCompletionQueue::with_backpressure(capacity);
    assert!(result.is_ok(), "seed={seed} capacity={capacity} {result:?}");
    let Ok((queue, rx)) = result else { return };
    let mut receiver: Option<Receiver<_>> = Some(rx);
    let mut model = Model {
        capacity,
        pending: Vec::with_capacity(capacity),
        warnings: Some(Vec::with_capacity(capacity)),
    };
    for (step, op) in (1_u64..).zip(schedule(capacity, choose)) {
        let trace = (seed, capacity, step, op);
        match op {
            Op::Submit => {
                let actual = queue.enqueue_with_backpressure_warning_outcome(ticket(step));
                assert_eq!(actual, model.submit(step), "{trace:?}");
            }
            Op::Complete => {
                let expected = take_first(&mut model.pending).map(ticket);
                assert_eq!(queue.dequeue(), expected, "{trace:?}");
            }
            Op::Read => {
                let actual = receiver.as_ref().map(Receiver::try_recv);
                assert_eq!(actual, Some(model.read()), "{trace:?}");
            }
            Op::Disconnect => {
                receiver = None;
                model.warnings = None;
            }
        }
        let depth = model.pending.len();
        assert_eq!(queue.capacity(), capacity, "{trace:?}");
        assert_eq!(queue.len(), depth, "{trace:?}");
        assert_eq!(
            queue.remaining_capacity(),
            capacity.saturating_sub(depth),
            "{trace:?}"
        );
        assert_eq!(queue.is_full(), depth == capacity, "{trace:?}");
        assert_eq!(queue.is_empty(), depth == 0, "{trace:?}");
    }
}

#[test]
fn seeded_queue_and_warning_schedules() {
    dst::campaign(|sim| {
        for capacity in [1, 2, 4, 5, 6, 9, 10, 11, 16, 31] {
            let seed = sim.seed();
            simulate(seed, capacity, |limit| sim.choose(limit));
        }
    });
}

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

// One shortest setup plus one edge per row, including self-loops. Replay twice
// because enqueue hides the warning outcome but must still send the warning.
#[test]
fn action_queue_replays_tlc_edges() -> Result<(), String> {
    let rows = include_str!("action_queue_dst/ActionQueue.trace");
    check_assert_eq!(rows.lines().count(), 10_355);
    for row in rows.lines() {
        let fields = row.split_whitespace().collect::<Vec<_>>();
        let [cap, mode, steps, result, items, warnings] = fields.as_slice() else {
            return Err(format!("invalid TLC edge: {row}"));
        };
        let cap = cap.parse::<usize>().map_err(|_| row.to_owned())?;
        for plain in [false, true] {
            let mut run = Replay::start(cap, mode, plain)?;
            let mut reply = String::new();
            for step in steps.chars() {
                reply = run.call(step, row)?;
            }
            let hidden = plain && steps.ends_with('S') && *result != "QueueFull:NotSent";
            let expected = if hidden { "Ok" } else { *result };
            check_assert_eq!(reply, expected, "{row} plain={plain}");
            run.drain(items, warnings, row)?;
        }
    }
    Ok(())
}

struct Replay {
    queue: BoundedActionCompletionQueue,
    rx: Option<Receiver<BackpressureWarning>>,
    accepted: u64,
    plain: bool,
    cap: usize,
}

impl Replay {
    fn start(cap: usize, mode: &str, plain: bool) -> Result<Self, String> {
        let (queue, rx) = match mode {
            "Open" => {
                BoundedActionCompletionQueue::with_backpressure(cap).map(|(q, r)| (q, Some(r)))
            }
            "Absent" => BoundedActionCompletionQueue::new(cap).map(|q| (q, None)),
            _ => return Err(format!("unknown mode {mode}")),
        }
        .map_err(|e| format!("{e:?}"))?;
        Ok(Self {
            queue,
            rx,
            accepted: 0,
            plain,
            cap,
        })
    }

    fn submit(&mut self, row: &str) -> Result<String, String> {
        let next = self.accepted.saturating_add(1);
        let (status, outcome) = if self.plain {
            (self.queue.enqueue(ticket(next)), Outcome::NotSent)
        } else {
            self.queue
                .enqueue_with_backpressure_warning_outcome(ticket(next))
        };
        match status {
            Ok(()) => {
                self.accepted = next;
                Ok(if self.plain {
                    "Ok".to_owned()
                } else {
                    format!("{outcome:?}")
                })
            }
            Err(ActionQueueError::QueueFull { capacity }) => {
                check_assert_eq!(capacity.get(), self.cap, "{row}");
                Ok(format!("QueueFull:{outcome:?}"))
            }
            Err(e) => Err(format!("{row}: {e:?}")),
        }
    }

    fn call(&mut self, step: char, row: &str) -> Result<String, String> {
        match step {
            'S' => self.submit(row),
            'C' => match self.queue.dequeue() {
                Some(t) => {
                    let seq = u64::try_from(t.idempotency_key).map_err(|_| row)?;
                    check_assert_eq!(t, ticket(seq), "{row}");
                    Ok(t.idempotency_key.to_string())
                }
                None => Ok("Empty".to_owned()),
            },
            'R' => match self.rx.as_ref().ok_or(row)?.try_recv() {
                Ok(w) => {
                    check_assert_eq!(w.capacity, self.cap, "{row}");
                    Ok(w.depth.to_string())
                }
                Err(TryRecvError::Empty) => Ok("Empty".to_owned()),
                Err(e) => Err(format!("{row}: {e:?}")),
            },
            'D' => {
                drop(self.rx.take().ok_or(row)?);
                Ok("None".to_owned())
            }
            _ => Err(row.to_owned()),
        }
    }

    fn drain(&mut self, items: &str, warnings: &str, row: &str) -> Result<(), String> {
        let depth = items.split(',').filter(|s| *s != "-").count();
        check_assert_eq!(self.queue.capacity(), self.cap, "{row}");
        check_assert_eq!(self.queue.len(), depth, "{row}");
        check_assert_eq!(
            self.queue.remaining_capacity(),
            self.cap.saturating_sub(depth),
            "{row}"
        );
        check_assert_eq!(self.queue.is_full(), depth == self.cap, "{row}");
        check_assert_eq!(self.queue.is_empty(), depth == 0, "{row}");
        for (step, expected) in [('C', items), ('R', warnings)] {
            if step == 'R' && self.rx.is_none() {
                check_assert_eq!(expected, "-", "{row}");
                continue;
            }
            for value in expected.split(',').filter(|s| *s != "-") {
                check_assert_eq!(self.call(step, row)?, value, "{row}");
            }
            check_assert_eq!(self.call(step, row)?, "Empty", "{row}");
        }
        Ok(())
    }
}
