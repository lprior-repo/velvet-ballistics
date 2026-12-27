const CALLS: [&str; 1] = ["listener_policy::next"];

#[path = "crates/vb_ipc/src/server/reactor.rs"]
mod reactor {
impl IpcServer {
    fn accept_pending(&mut self, first_new: usize) -> Result<(), IpcServerError> {
        if self.shutdown_requested || !(self.accept_ready || self.accept_deferred) {
            return Ok(());
        }
        for calls_left in (0..MAX_CLIENTS).rev() {
            if self.room(first_new) == Room::Wait {
                self.accept_ready = true;
                break;
            }
            let accepted = accept_stream(&self.listener);
            if !self.accept_step(accepted, calls_left == 0, first_new)? {
                break;
            }
        }
        Ok(())
    }

    fn accept_step(
        &mut self,
        accepted: std::io::Result<mio::net::UnixStream>,
        last: bool,
        first_new: usize,
    ) -> Result<bool, IpcServerError> {
        let step = listener_policy::next(accept_outcome(&accepted), last);
        self.accept_ready = step == AcceptStep::Soon;
        self.accept_deferred = step == AcceptStep::Later;
        match (step, accepted) {
            (_, Ok(stream)) => self.admit_client(stream, first_new),
            (AcceptStep::Stop, Err(source)) => return Err(IpcServerError::AcceptFailed { source }),
            (AcceptStep::Later, Err(source)) => {
                self.last_client_error = Some(IpcServerError::AcceptFailed { source });
            }
            _ => {}
        }
        Ok(step == AcceptStep::Continue)
    }

}
}

#[path = "crates/vb_ipc/src/server/reactor.rs"]
mod reactor {
fn accept_outcome<T>(accepted: &std::io::Result<T>) -> AcceptOutcome {
    use std::io::ErrorKind::{Interrupted, InvalidInput, WouldBlock};
    const BAD_DESCRIPTOR: i32 = 9;
    match accepted {
        Ok(_) => AcceptOutcome::Accepted,
        Err(source) => match source.kind() {
            WouldBlock => AcceptOutcome::WouldBlock,
            Interrupted => AcceptOutcome::Interrupted,
            InvalidInput => AcceptOutcome::Broken,
            _ if source.raw_os_error() == Some(BAD_DESCRIPTOR) => AcceptOutcome::Broken,
            _ => AcceptOutcome::Failed,
        },
    }
}

}
