//! Exact obligation identities. Every site is local to one compilation, including imports.
use crate::{Check, Proof, need};
use std::collections::BTreeSet;
#[derive(Default)]
pub(crate) struct Ledger {
    entries: BTreeSet<String>,
    bytes: usize,
}
impl Ledger {
    pub(crate) fn add(&mut self, key: String) -> Check<()> {
        self.bytes = self.bytes.checked_add(key.len()).ok_or("E_SIZE")?;
        need(
            self.entries.len() < 65536 && self.bytes <= 8_388_608,
            "E_SIZE",
        )?;
        need(self.entries.insert(key), "E_DUPLICATE_OBLIGATION")
    }

    pub(crate) fn reconcile(self, actual: Self, p: &mut Proof) -> Check<()> {
        let n = self.entries.len();
        need(n > 0 && n == actual.entries.len(), "E_COVERAGE")?;
        let mut cursor = 0;
        for (required, seen) in self.entries.iter().zip(&actual.entries) {
            cursor =
                crate::proof::coverage::advance(cursor, n, required == seen).ok_or("E_COVERAGE")?;
            p.note("covered", required)?;
        }
        need(cursor == n, "E_COVERAGE")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn set(keys: &[&str]) -> Check<Ledger> {
        let mut ledger = Ledger::default();
        for key in keys {
            ledger.add((*key).into())?;
        }
        Ok(ledger)
    }
    #[test]
    fn duplicates_holes_and_rewiring() -> Check<()> {
        let mut p = Proof::new(10000)?;
        let expected = ["a ok 0 b", "a err 0 c"];
        need(set(&["a ok 0 b", "a ok 0 b"]).is_err(), "E_TEST")?;
        for wrong in [
            &["a ok 0 b"][..],
            &["a ok 0 c", "a err 0 b"],
            &["a ok 0 b", "a err 1 c"],
        ] {
            need(
                set(&expected)?.reconcile(set(wrong)?, &mut p).is_err(),
                "E_TEST",
            )?;
        }
        set(&expected)?.reconcile(set(&["a err 0 c", "a ok 0 b"])?, &mut p)
    }
}
