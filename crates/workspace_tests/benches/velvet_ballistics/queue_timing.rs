use std::time::Duration;

pub(super) fn explicit_budget(value: Option<&str>) -> Result<Option<u64>, std::num::ParseIntError> {
    value.map(str::parse).transpose()
}

#[derive(Default)]
pub(super) struct Timing {
    total: Duration,
    maximum: Duration,
}

impl Timing {
    pub(super) fn record(&mut self, elapsed: Duration) {
        self.total = self.total.saturating_add(elapsed);
        self.maximum = self.maximum.max(elapsed);
    }

    pub(super) fn total(&self) -> Duration {
        self.total
    }

    pub(super) fn maximum(&self) -> Duration {
        self.maximum
    }
}
