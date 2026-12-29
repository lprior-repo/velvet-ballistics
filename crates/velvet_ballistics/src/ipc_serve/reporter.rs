use std::io;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const REPORT_INTERVAL: Duration = Duration::from_millis(250);
const REPORT_QUEUE_CAPACITY: usize = 16;

pub(crate) struct IpcReporter {
    sender: Option<SyncSender<String>>,
    writer: Option<JoinHandle<()>>,
    last_report: Option<Instant>,
}

impl IpcReporter {
    pub(crate) fn new() -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(REPORT_QUEUE_CAPACITY);
        let writer = thread::Builder::new()
            .name("vb-ipc-stderr".to_owned())
            .spawn(move || {
                while let Ok(message) = receiver.recv() {
                    crate::output::write_stderr_line(std::format_args!("{message}"));
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            writer: Some(writer),
            last_report: None,
        })
    }

    pub(crate) fn client_error(&mut self, error: vb_ipc::server::IpcServerError) {
        self.try_report(format!("ipc peer error: {error}"));
    }

    pub(crate) fn dropped_command(&mut self, dropped: vb_runtime::trace::DroppedCommand) {
        self.try_report(format!(
            "run {}: an accepted command was dropped: {} ({} since start)",
            dropped.run.get(),
            dropped.reason,
            dropped.total
        ));
    }

    fn try_report(&mut self, message: String) {
        let now = Instant::now();
        if self
            .last_report
            .is_some_and(|last| now.duration_since(last) < REPORT_INTERVAL)
        {
            return;
        }
        self.last_report = Some(now);
        let Some(sender) = self.sender.as_ref() else {
            return;
        };
        match sender.try_send(message) {
            Ok(()) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

impl Drop for IpcReporter {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(writer) = self.writer.take()
            && writer.join().is_err()
        {
            // Background reporter thread panicked during shutdown; ignore during drop.
        }
    }
}
