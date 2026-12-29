//! Which functions each census replay was seen to run. `census_executed.tsv` is
//! written by scripts/measure-census-coverage.sh from an instrumented run; its
//! first line names the commit that was measured.
use super::manifest::Row;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Executed<'a> {
    by_replay: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

impl<'a> Executed<'a> {
    pub(super) fn parse(text: &'a str) -> Result<Self, String> {
        let mut lines = text.lines();
        let commit = lines
            .next()
            .and_then(|line| line.strip_prefix("measured\t"));
        if !commit.is_some_and(|id| id.len() == 40 && id.chars().all(|c| c.is_ascii_hexdigit())) {
            return Err("the coverage ledger does not name the commit it was measured at".into());
        }
        let mut by_replay: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for line in lines {
            let (replay, function) = line
                .split_once('\t')
                .filter(|(selector, target)| {
                    !selector.trim().is_empty()
                        && !target.trim().is_empty()
                        && !target.contains('\t')
                })
                .ok_or_else(|| format!("coverage ledger line {line} needs two nonempty fields"))?;
            if !by_replay.entry(replay).or_default().insert(function) {
                return Err(format!("coverage ledger repeats {function} for {replay}"));
            }
        }
        Ok(Self { by_replay })
    }

    pub(super) fn ran(&self, replay: &str, function: &str) -> bool {
        self.by_replay
            .get(replay)
            .is_some_and(|functions| functions.contains(function))
    }

    /// Every entry speaks of a function that a bound row still holds, and every
    /// bound row has at least one function that its replay runs.
    pub(super) fn verify(&self, rows: &[Row], assigned: &[Vec<&str>]) -> Result<(), String> {
        let mut used = 0usize;
        for (row, functions) in rows.iter().zip(assigned) {
            let ran = functions
                .iter()
                .filter(|function| row.bound() && self.ran(&row.test, function))
                .count();
            if row.bound() && ran == 0 {
                return Err(format!(
                    "census row {} is bound, but {} ran none of its functions",
                    row.key, row.test
                ));
            }
            if row.is_unmeasured() && functions.iter().any(|f| self.ran(&row.test, f)) {
                return Err(format!(
                    "census row {} was measured, so it is bound",
                    row.key
                ));
            }
            used = used.saturating_add(ran);
        }
        let listed: usize = self.by_replay.values().map(BTreeSet::len).sum();
        if used == listed {
            Ok(())
        } else {
            Err(format!(
                "coverage ledger has {listed} entries, but only {used} name a function of a row bound to that replay"
            ))
        }
    }
}

#[cfg(test)]
mod tests;
