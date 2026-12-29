#![forbid(unsafe_code)]

#[path = "../src/recovery/full/parallel_ledger.rs"]
mod parallel_ledger;

use parallel_ledger::{Lanes, after};

#[derive(Debug, PartialEq, Eq)]
enum Refusal {
    Open,
    Close,
    Reopen,
}

fn replay(held: u16, open: u16, close: u16, reopen: u16) -> Result<u16, Refusal> {
    let opened = after(held, Lanes::Open(open)).ok_or(Refusal::Open)?;
    let remaining = after(opened, Lanes::Close(close)).ok_or(Refusal::Close)?;
    after(remaining, Lanes::Open(reopen)).ok_or(Refusal::Reopen)
}

#[test]
fn later_rows_cannot_repair_the_first_invalid_prefix() {
    // Net balances MAX and zero both fit, but an intermediate count does not.
    assert_eq!(replay(u16::MAX, 1, 1, 0), Err(Refusal::Open));
    assert_eq!(replay(0, 0, 1, 1), Err(Refusal::Close));
    assert_eq!(replay(1, 1, 1, u16::MAX), Err(Refusal::Reopen));
}

#[test]
fn exact_capacity_and_empty_are_reusable_balances() {
    assert_eq!(after(u16::MAX, Lanes::Keep), Some(u16::MAX));
    assert_eq!(replay(65_534, 1, u16::MAX, 1), Ok(1));
    assert_eq!(replay(100, 20, 10, 5), Ok(115));
}
