use std::cell::Cell;
use std::convert::Infallible;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_millis(250);
const CAPACITY: usize = 16;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    Queued,
    Full,
    Disconnected,
}

pub(crate) struct Diagnostics {
    sender: Cell<Option<SyncSender<String>>>,
    finished: mpsc::Receiver<Infallible>,
    last: Option<Instant>,
}

impl Diagnostics {
    pub(crate) fn start(write: impl Fn(String) + Send + 'static) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(CAPACITY);
        let (done, finished) = mpsc::channel();
        std::thread::Builder::new()
            .name("vb-ipc-stderr".to_owned())
            .spawn(move || {
                for message in receiver {
                    write(message);
                }
                // Closing the sole sender signals completion even if shutdown
                // already timed out and there is no listener left.
                drop(done);
            })?;
        Ok(Self {
            sender: Cell::new(Some(sender)),
            finished,
            last: None,
        })
    }

    /// Best effort: shed only the new line on pressure. Never block the IPC
    /// loop or retry a writer that has permanently disconnected.
    pub(crate) fn notice(&self, message: String) -> Delivery {
        let Some(sender) = self.sender.take() else {
            return Delivery::Disconnected;
        };
        let outcome = match sender.try_send(message) {
            Ok(()) => Delivery::Queued,
            Err(TrySendError::Full(_)) => Delivery::Full,
            Err(TrySendError::Disconnected(_)) => return Delivery::Disconnected,
        };
        self.sender.set(Some(sender));
        outcome
    }

    pub(crate) fn limited(&mut self, message: impl FnOnce() -> String, now: Instant) {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) < INTERVAL)
        {
            return;
        }
        self.last = Some(now);
        self.notice(message());
    }
}

impl Drop for Diagnostics {
    fn drop(&mut self) {
        // Allow ordinary output to flush, but never join a writer blocked on a full pipe.
        if self.sender.take().is_some() {
            match self.finished.recv_timeout(INTERVAL) {
                Err(mpsc::RecvTimeoutError::Disconnected) => {} // Writer finished.
                Err(mpsc::RecvTimeoutError::Timeout) => {} // Leave the blocked writer detached.
                Ok(never) => match never {},
            }
        }
    }
}

#[cfg(test)]
impl Diagnostics {
    pub(crate) fn last_report(&self) -> Option<Instant> {
        self.last
    }
}

// The standalone queue replay also builds these tests without the CLI test macros.
#[cfg(test)]
#[track_caller]
pub(crate) fn compare<A, B>(actual: A, expected: B) -> std::io::Result<()>
where
    A: PartialEq<B> + std::fmt::Debug,
    B: std::fmt::Debug,
{
    if actual != expected {
        return Err(std::io::Error::other(format!(
            "{}: expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        )));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn after(base: Instant, elapsed: Duration) -> std::io::Result<Instant> {
    base.checked_add(elapsed)
        .ok_or_else(|| std::io::Error::other("reporter timestamp overflow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_effort_notice_distinguishes_backpressure_from_writer_loss() {
        let (sender, receiver) = mpsc::sync_channel(1);
        let (done, finished) = mpsc::channel();
        let log = Diagnostics {
            sender: Cell::new(Some(sender)),
            finished,
            last: None,
        };
        assert_eq!(log.notice("first".into()), Delivery::Queued);
        assert_eq!(log.notice("excess".into()), Delivery::Full);
        assert_eq!(receiver.try_recv().as_deref(), Ok("first"));
        assert_eq!(log.notice("later".into()), Delivery::Queued);
        assert_eq!(receiver.try_recv().as_deref(), Ok("later"));
        drop(receiver);
        assert_eq!(log.notice("lost".into()), Delivery::Disconnected);
        assert!(log.sender.take().is_none());
        drop(done);
        drop(log);
    }

    #[test]
    fn vb124_rate_boundary() -> std::io::Result<()> {
        let (tx, rx) = mpsc::channel();
        let mut log = Diagnostics::start(move |line| drop(tx.send(line)))?;
        let now = Instant::now();
        log.limited(|| "first".into(), now);
        log.limited(|| "early".into(), after(now, Duration::from_millis(249))?);
        let boundary = after(now, INTERVAL)?;
        log.limited(|| "next".into(), boundary);
        compare(log.last_report(), Some(boundary))?;
        drop(log);
        compare(rx.try_iter().collect::<Vec<_>>(), ["first", "next"])
    }

    #[test]
    fn vb124_full_queue_and_blocked_writer_do_not_hold_shutdown() -> std::io::Result<()> {
        let (tx, rx) = mpsc::channel::<()>();
        let log = Diagnostics::start(move |_| {
            let _release = rx.recv_timeout(Duration::from_secs(5));
        })?;
        let start = Instant::now();
        for _ in 0..CAPACITY + 2 {
            log.notice("poll".into());
        }
        drop(log);
        if start.elapsed() >= Duration::from_secs(2) {
            return Err(std::io::Error::other(
                "blocked writer held shutdown for at least two seconds",
            ));
        }
        drop(tx);
        Ok(())
    }
}
