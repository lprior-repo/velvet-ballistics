const CALLS: [&str; 2] = ["charge_for", "charges_live"];

#[path = "crates/vb_storage/src/journal/startup_discovery.rs"]
mod startup_discovery {
impl LiveBudget {
    fn charge<E: std::error::Error + 'static>(
        &mut self,
        group: RunGroup,
    ) -> Result<(), StartupDiscoveryError<E>> {
        if charge_for(group.has_admission, group.is_terminal) == Charge::Free {
            return Ok(());
        }
        self.rows = self
            .rows
            .checked_add(group.rows)
            .ok_or(StartupDiscoveryError::InvalidLimit)?;
        if self.rows > self.max_rows {
            return Err(StartupDiscoveryError::RowLimitExceeded {
                limit: self.max_rows,
            });
        }
        self.bytes = self
            .bytes
            .checked_add(group.bytes)
            .filter(|total| *total <= self.max_bytes)
            .ok_or(StartupDiscoveryError::ByteLimitExceeded {
                limit: self.max_bytes,
            })?;
        Ok(())
    }

}
}
