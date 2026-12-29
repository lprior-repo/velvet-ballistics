use super::{SharedQuotaLedger, checks};
use crate::RuntimeError;

#[test]
fn overflow_caps_request_without_spending_retry_room() -> proptest::test_runner::TestCaseResult {
    let ledger = SharedQuotaLedger::new();
    let used = u64::MAX - 1;
    ledger.reserve(None, used)?;
    let denied = Err(RuntimeError::ResourceQuotaExceeded {
        resource: checks::GLOBAL,
        requested: u64::MAX,
        available: u64::MAX,
    });
    proptest::prop_assert_eq!(ledger.reserve(None, 2), denied);
    proptest::prop_assert_eq!(ledger.global_usage(), used);
    ledger.release(None, 254)?;
    ledger.reserve(None, 255)?;
    proptest::prop_assert_eq!(ledger.global_usage(), u64::MAX);
    Ok(())
}

#[test]
fn refused_reservation_and_over_refund_preserve_last_unit() -> proptest::test_runner::TestCaseResult
{
    let ledger = SharedQuotaLedger::new();
    let limit = u64::from(u32::MAX);
    ledger.set_limits(limit, limit)?;
    ledger.reserve(None, limit - 1)?;
    let denied = Err(RuntimeError::ResourceQuotaExceeded {
        resource: checks::GLOBAL,
        requested: limit + 1,
        available: limit,
    });
    proptest::prop_assert_eq!(ledger.reserve(None, 2), denied);
    let underflow = Err(RuntimeError::ResourceAccountingUnderflow {
        resource: checks::GLOBAL,
    });
    proptest::prop_assert_eq!(ledger.release(None, limit), underflow);
    proptest::prop_assert_eq!(ledger.global_usage(), limit - 1);
    ledger.reserve(None, 1)?;
    proptest::prop_assert_eq!(ledger.global_usage(), limit);
    Ok(())
}
