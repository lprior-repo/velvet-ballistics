const CALLS: [&str; 1] = ["listener_policy::next"];

#[path = "crates/vb_ipc/src/server/reactor.rs"]
mod reactor {
impl IpcServer {
    fn accept_pending(&mut self) -> Result<(), IpcServerError> {
        if self.shutdown_requested || !(self.accept_ready || self.accept_deferred) {
            return Ok(());
        }
        self.accept_deferred = false;
        for _ in 0..MAX_CLIENTS {
            let accepted = self.listener.accept();
            if !self.accept_step(accepted)? {
                break;
            }
        }
        Ok(())
    }

    fn accept_step(
        &mut self,
        accepted: std::io::Result<(mio::net::UnixStream, std::os::unix::net::SocketAddr)>,
    ) -> Result<bool, IpcServerError> {
        let step = listener_policy::next(accept_outcome(&accepted));
        match (step, accepted) {
            (AcceptStep::Admit, Ok((stream, _))) => {
                self.admit_client(stream);
                Ok(true)
            }
            (AcceptStep::Again, _) => Ok(true),
            (AcceptStep::Stop, Err(source)) => Err(IpcServerError::AcceptFailed { source }),
            (AcceptStep::Defer, Err(source)) => {
                self.accept_ready = false;
                self.accept_deferred = true;
                self.last_client_error = Some(IpcServerError::AcceptFailed { source });
                Ok(false)
            }
            _ => {
                self.accept_ready = false;
                Ok(false)
            }
        }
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
