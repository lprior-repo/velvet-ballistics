use super::{CarrierError, CarrierUsage, ContinuationCarrierBudget};
use crate::test_assertions::TestResult;
use vb_core::value_store::transport::CheckpointTransportError;

// Unique sorted Loan rows printed by specs/tla/CarrierLoan.tla (TLC revisits edges).
const ROWS: &str = include_str!("../../tests/fixtures/carrier_loan.txt");

fn replay(charge: Option<CarrierUsage>) -> TestResult<String> {
    let mut account = ContinuationCarrierBudget::new(128, 898, 1539)?;
    let loan = account.component_allowance()?;
    check_assert_eq!(loan.limits(), (2, 3));
    let result = if let Some(usage) = charge {
        match loan.absorb(usage) {
            Ok(()) => "Accepted",
            Err(CarrierError::Bounds(CheckpointTransportError::Budget("allocation_bytes"))) => {
                "Allocation"
            }
            Err(CarrierError::Bounds(CheckpointTransportError::Budget("work"))) => "Work",
            Err(error) => return Err(error.into()),
        }
    } else {
        drop(loan);
        "Dropped"
    };
    let before = account.usage();
    let status = match account.reserve_outer() {
        Ok(()) => "Open",
        Err(CarrierError::AccountClosed) => "Closed",
        Err(error) => return Err(error.into()),
    };
    let retry = match account.component_allowance() {
        Ok(_) => "Loan",
        Err(CarrierError::AccountClosed) => "NoLoan",
        Err(error) => return Err(error.into()),
    };
    check_assert_eq!(account.usage(), before);
    let request = charge.unwrap_or_default();
    Ok(format!(
        "Loan|{}|{}|{result}|{}|{}|{status}|{retry}",
        request.allocation_bytes, request.work, before.allocation_bytes, before.work
    ))
}

#[test]
fn carrier_loan_replays_tlc_lifecycle() -> TestResult {
    let mut rows = vec![replay(None)?];
    for allocation_bytes in 0..=3 {
        for work in [0, 2, 3, 4] {
            rows.push(replay(Some(CarrierUsage {
                allocation_bytes,
                work,
            }))?);
        }
    }
    rows.sort_unstable();
    check_assert_eq!(rows, ROWS.lines().collect::<Vec<_>>());
    Ok(())
}
