use std::sync::mpsc::{self, SyncSender};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_millis(250);
const CAPACITY: usize = 16;

pub(crate) struct Diagnostics {
    sender: Option<SyncSender<String>>,
    finished: mpsc::Receiver<()>,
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
                let _notified = done.send(());
            })?;
        Ok(Self {
            sender: Some(sender),
            finished,
            last: None,
        })
    }

    pub(crate) fn notice(&self, message: String) {
        if let Some(sender) = &self.sender {
            drop(sender.try_send(message));
        }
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
        self.sender.take();
        let _completion = self.finished.recv_timeout(INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vb124_rate_boundary() -> std::io::Result<()> {
        let (tx, rx) = mpsc::channel();
        let mut log = Diagnostics::start(move |line| drop(tx.send(line)))?;
        let now = Instant::now();
        log.limited(|| "first".into(), now);
        log.limited(|| "early".into(), now + Duration::from_millis(249));
        log.limited(|| "next".into(), now + INTERVAL);
        assert_eq!(log.last_report(), Some(now + INTERVAL));
        drop(log);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), ["first", "next"]);
        Ok(())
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
        assert!(start.elapsed() < Duration::from_secs(2));
        drop(tx);
        Ok(())
    }
}

#[cfg(test)]
impl Diagnostics {
    pub(crate) fn last_report(&self) -> Option<Instant> {
        self.last
    }
}
