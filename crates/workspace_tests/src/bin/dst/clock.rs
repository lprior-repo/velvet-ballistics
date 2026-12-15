//! Deterministic scheduling model. Times are integer milliseconds.
//! The model assumes one atomic journal append and a separate reply transport.
//! It does not execute the Rust runtime or emulate physical storage.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

mod driver;
use driver::add;
pub use driver::{Clock, Decision, Driver, Error};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tie {
    StandaloneInsertion,
    AdmittedRunId,
}

/// An independent linear scan oracle for the two timer implementations.
pub struct Timers {
    tie: Tie,
    serial: u64,
    active: BTreeMap<u64, (u64, u64, u64)>,
}

impl Timers {
    pub fn new(tie: Tie) -> Self {
        Self {
            tie,
            serial: 0,
            active: BTreeMap::new(),
        }
    }

    pub fn set(&mut self, run: u64, deadline: u64) -> Result<u64, Error> {
        let generation = add(self.active.get(&run).map_or(0, |entry| entry.2), 1)?;
        self.serial = add(self.serial, 1)?;
        let rank = match self.tie {
            Tie::StandaloneInsertion => self.serial,
            Tie::AdmittedRunId => run,
        };
        self.active.insert(run, (deadline, rank, generation));
        Ok(generation)
    }

    pub fn cancel(&mut self, run: u64) -> bool {
        self.active.remove(&run).is_some()
    }

    pub fn pop_due(&mut self, now: u64) -> Option<(u64, u64)> {
        let (&run, &(deadline, _, generation)) =
            self.active.iter().min_by_key(|(_, entry)| **entry)?;
        if deadline > now {
            return None;
        }
        self.active.remove(&run);
        Some((run, generation))
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Outcome {
    Cancel,
    Complete,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Event {
    Submit(Outcome),
    LoseReply,
    Restart,
    Deliver,
    Retry,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Replay {
    pub trace: Vec<Decision<Event>>,
    pub journal: Vec<Outcome>,
    pub live: Option<Outcome>,
    pub replies: Vec<Outcome>,
}

impl Replay {
    fn submit(&mut self, request: Outcome) -> Outcome {
        *self.live.get_or_insert_with(|| {
            self.journal.push(request);
            request
        })
    }
}

/// Seeds 0 through 23 enumerate every tie order. Higher seeds repeat modulo 24.
pub fn scenario(mut seed: u64) -> Result<Replay, Error> {
    let mut driver = Driver::new(Clock::new(Some(1_700_000_000_000)));
    let mut events = std::collections::VecDeque::from([
        Event::Submit(Outcome::Cancel),
        Event::Submit(Outcome::Complete),
        Event::LoseReply,
        Event::Restart,
    ]);
    for rank in 0..4 {
        let radix = 4_u64.saturating_sub(rank);
        let index = seed.checked_rem(radix).ok_or(Error::Overflow)?;
        seed = seed.checked_div(radix).ok_or(Error::Overflow)?;
        let event = events
            .remove(usize::try_from(index).map_err(|_| Error::Overflow)?)
            .ok_or(Error::Overflow)?;
        driver.schedule(10, rank, event)?;
    }
    // The external client and transport survive a server restart. Any rank
    // for LoseReply arms the same first delivery after the four tied events.
    driver.schedule(11, 0, Event::Deliver)?;
    let mut replay = Replay::default();
    let mut original = None;
    let mut outbound = None;
    let mut armed = false;
    driver.run(8, |driver, decision| {
        replay.trace.push(decision);
        match decision.event {
            Event::Submit(request) => {
                let outcome = replay.submit(request);
                if original.is_none() {
                    original = Some(request);
                    outbound = Some(outcome);
                }
            }
            Event::Restart => replay.live = replay.journal.last().copied(),
            Event::LoseReply => armed = true,
            Event::Deliver => {
                let reply = outbound.take().ok_or(Error::MissingReply)?;
                if armed {
                    armed = false;
                    driver.schedule(decision.clock.wait_due(1)?, 0, Event::Retry)?;
                } else {
                    replay.replies.push(reply);
                }
            }
            Event::Retry => {
                outbound = Some(replay.submit(original.ok_or(Error::MissingReply)?));
                driver.schedule(decision.clock.elapsed(), 0, Event::Deliver)?;
            }
        }
        Ok(())
    })?;
    Ok(replay)
}

#[cfg(test)]
mod tests;
