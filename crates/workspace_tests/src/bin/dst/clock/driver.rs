//! Deterministic event ordering shared by the model and runtime tests.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Past,
    Overflow,
    Unavailable,
    Exhausted,
    MissingReply,
}

pub(super) fn add(a: u64, b: u64) -> Result<u64, Error> {
    a.checked_add(b).ok_or(Error::Overflow)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Clock {
    elapsed: u64,
    wall: Option<u64>,
}

impl Clock {
    pub fn new(wall: Option<u64>) -> Self {
        Self { elapsed: 0, wall }
    }

    pub fn elapsed(self) -> u64 {
        self.elapsed
    }

    pub fn wall(self) -> Option<u64> {
        self.wall
    }

    pub fn set_wall(&mut self, wall: Option<u64>) {
        self.wall = wall;
    }

    pub fn advance(&mut self, at: u64) -> Result<(), Error> {
        let delta = at.checked_sub(self.elapsed).ok_or(Error::Past)?;
        self.wall = self.wall.map(|now| add(now, delta)).transpose()?;
        self.elapsed = at;
        Ok(())
    }

    /// A resumed wait or ask reuses its full slot duration.
    pub fn wait_due(self, delay: u64) -> Result<u64, Error> {
        add(self.elapsed, delay)
    }

    /// Retry timers use a persisted Unix deadline and a one millisecond guard.
    pub fn retry_due(self, deadline: u64) -> Result<u64, Error> {
        let wall = self.wall.ok_or(Error::Unavailable)?;
        self.wait_due(add(deadline.saturating_sub(wall), 1)?)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decision<E> {
    pub clock: Clock,
    pub rank: u64,
    pub ordinal: u64,
    pub event: E,
}

pub struct Driver<E> {
    clock: Clock,
    queue: BTreeMap<(u64, u64, u64), E>,
    pub(super) serial: u64,
}

impl<E> Driver<E> {
    pub fn new(clock: Clock) -> Self {
        Self {
            clock,
            queue: BTreeMap::new(),
            serial: 0,
        }
    }

    pub fn schedule(&mut self, at: u64, rank: u64, event: E) -> Result<(), Error> {
        if at < self.clock.elapsed() {
            return Err(Error::Past);
        }
        let ordinal = self.serial;
        self.serial = add(ordinal, 1)?;
        self.queue.insert((at, rank, ordinal), event);
        Ok(())
    }

    /// Callbacks can enqueue children, including at the same offset.
    pub fn run(
        &mut self,
        limit: usize,
        mut dispatch: impl FnMut(&mut Self, Decision<E>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        for _ in 0..limit {
            let Some(entry) = self.queue.first_entry() else {
                return Ok(());
            };
            let &(at, rank, ordinal) = entry.key();
            self.clock.advance(at)?;
            let decision = Decision {
                clock: self.clock,
                rank,
                ordinal,
                event: entry.remove(),
            };
            dispatch(self, decision)?;
        }
        if self.queue.is_empty() {
            Ok(())
        } else {
            Err(Error::Exhausted)
        }
    }
}
