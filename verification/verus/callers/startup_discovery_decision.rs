const CALLS: [&str; 1] = ["decision::judge"];

#[path = "crates/vb_storage/src/journal/startup_discovery.rs"]
mod startup_discovery {
impl RunRows {
    fn absorb(&mut self, row: Row) {
        self.rows = self.rows.saturating_add(1);
        self.encoded_bytes = self.encoded_bytes.saturating_add(row.encoded_bytes);
        match row.meaning {
            Ok(RowMeaning::Header) => {}
            Ok(RowMeaning::Event { admission, over }) => {
                self.admission = admission.or(self.admission);
                // Rows of one run arrive in sequence order, so the last event is the newest.
                self.over = over.unwrap_or(self.over);
            }
            Err(error) => {
                self.damage.get_or_insert(error);
            }
        }
    }

    fn describe(self, limit: RunLimit) -> StartupRun {
        let verdict = judge(
            self.damage.is_some(),
            self.over,
            self.rows <= limit.rows && self.encoded_bytes <= limit.encoded_bytes,
            self.admission.is_some(),
        );
        let state = match (verdict, self.damage) {
            (_, Some(error)) => StartupRunState::Damaged(error),
            (RowsVerdict::Over, None) => StartupRunState::Over,
            (RowsVerdict::Damaged | RowsVerdict::TooLarge, None) => StartupRunState::TooLarge {
                rows: self.rows,
                encoded_bytes: self.encoded_bytes,
            },
            (RowsVerdict::NeverAdmitted, None) => StartupRunState::NeverAdmitted,
            (RowsVerdict::Live, None) => StartupRunState::Live,
        };
        StartupRun {
            run: self.run,
            state,
            admission: self.admission,
        }
    }

}
}
