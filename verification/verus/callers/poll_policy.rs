const CALLS: [&str; 2] = ["poll_policy::mode", "poll_policy::replace"];

#[path = "crates/vb_ipc/src/server/reactor.rs"]
mod reactor {
impl IpcServer {
    pub(super) fn poll_turn(
        &mut self,
        runtime: &mut Runtime,
        timeout: Option<Duration>,
        mut resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<(), IpcServerError> {
        let timeout = match poll_policy::mode(self.has_ready_work(), self.accept_deferred) {
            Mode::Immediate => Some(Duration::ZERO),
            Mode::Retry => {
                let retry = Self::earliest(timeout, Duration::from_millis(100));
                self.effective_poll_timeout(Some(retry), super::now())
            }
            Mode::Wait => self.effective_poll_timeout(timeout, super::now()),
        };
        self.wait_for_events(timeout)?;
        self.record_events();
        let first_new = self.next_token;
        self.service_clients(runtime, super::borrow_workflow_resolver(&mut resolver), 0)?;
        self.accept_pending(first_new)?;
        self.service_clients(runtime, resolver, first_new)?;
        self.evict_idle_clients(super::now());
        Ok(())
    }
    fn earliest(current: Option<Duration>, next: Duration) -> Duration {
        if poll_policy::replace(current.map(|d| d.as_nanos()), next.as_nanos()) {
            next
        } else {
            current.unwrap_or(next)
        }
    }
    fn effective_poll_timeout(
        &self,
        requested: Option<Duration>,
        now: Instant,
    ) -> Option<Duration> {
        self.clients.values().fold(requested, |current, client| {
            let elapsed = now.saturating_duration_since(client.last_activity);
            let next = self.idle_timeout.saturating_sub(elapsed);
            Some(Self::earliest(current, next))
        })
    }
}
}
