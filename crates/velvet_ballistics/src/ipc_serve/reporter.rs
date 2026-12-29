#[path = "diagnostics.rs"]
mod diagnostics;
use diagnostics::Diagnostics;
use std::time::Instant;

pub(crate) struct IpcReporter(Diagnostics);

impl IpcReporter {
    pub(crate) fn new() -> std::io::Result<Self> {
        Diagnostics::start(|message| crate::output::write_stderr_line(format_args!("{message}")))
            .map(Self)
    }

    pub(crate) fn notice(&self, message: String) {
        self.0.notice(message);
    }

    pub(crate) fn client_error(&mut self, error: vb_ipc::server::IpcServerError) {
        self.0
            .limited(|| format!("ipc peer error: {error}"), Instant::now());
    }

    pub(crate) fn dropped_command(&mut self, dropped: vb_runtime::trace::DroppedCommand) {
        self.0.limited(
            || {
                format!(
                    "run {}: an accepted command was dropped: {} ({} since start)",
                    dropped.run.get(),
                    dropped.reason,
                    dropped.total
                )
            },
            Instant::now(),
        );
    }
}

#[cfg(test)]
#[path = "diagnostics_replay.rs"]
mod diagnostics_replay;
