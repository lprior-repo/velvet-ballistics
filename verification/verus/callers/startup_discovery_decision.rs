const CALLS: [&str; 1] = ["decision::judge"];

#[path = "crates/vb_storage/src/journal/startup_discovery.rs"]
mod startup_discovery {
impl<'j> RunScan<'j> {
    fn read_history(
        &self,
        run: RunId,
        rows: &mut RunRows,
        limit: RunLimit,
    ) -> Result<(), JournalError> {
        let ending = self.ending(run)?;
        if ending == Ending::Over {
            rows.over = true;
            rows.admission = self.first_admission(run)?;
            return Ok(());
        }
        for item in self.view.prefix(self.events, run_prefix_key(run)?) {
            rows.absorb(event_row(item)?);
            // A stale tail must not introduce an unbounded fallback scan. Stop at
            // the first witness that this retry cannot fit the startup budget.
            if ending == Ending::Stale && !rows.fits(limit) {
                rows.over = false;
                break;
            }
        }
        Ok(())
    }

    /// Inspect the same two-row suffix used for a terminal plus retry checkpoint.
    /// A terminal cannot end a newer attempt immediately preceding it.
    fn ending(&self, run: RunId) -> Result<Ending, JournalError> {
        let newest = self.view.prefix(self.events, run_prefix_key(run)?).rev();
        let mut terminal = None;
        for item in newest.take(ENDING_DEPTH) {
            let Ok(RowMeaning::Event { over, attempt, .. }) = event_row(item)?.meaning else {
                break;
            };
            if let Some(ended) = terminal {
                if attempt > ended && over == Some(false) {
                    return Ok(Ending::Stale);
                }
                break;
            }
            match over {
                Some(true) => terminal = Some(attempt),
                Some(false) => break,
                None => continue,
            }
        }
        Ok(if terminal.is_some() {
            Ending::Over
        } else {
            Ending::Open
        })
    }

}

impl RunRows {
    fn absorb(&mut self, row: Row) {
        self.rows = self.rows.saturating_add(1);
        self.encoded_bytes = self.encoded_bytes.saturating_add(row.encoded_bytes);
        match row.meaning {
            Ok(RowMeaning::Header) => {}
            Ok(RowMeaning::Event {
                admission,
                over,
                attempt,
            }) => {
                self.admission = admission.or(self.admission);
                self.newest_attempt = self.newest_attempt.max(attempt);
                if over != Some(true) || attempt == self.newest_attempt {
                    self.over = over.unwrap_or(self.over);
                }
            }
            Err(error) => {
                self.damage.get_or_insert(error);
            }
        }
    }

    fn fits(&self, limit: RunLimit) -> bool {
        self.rows <= limit.rows && self.encoded_bytes <= limit.encoded_bytes
    }

    fn describe(self, limit: RunLimit) -> StartupRun {
        let verdict = judge(
            self.damage.is_some(),
            self.over,
            self.fits(limit),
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
