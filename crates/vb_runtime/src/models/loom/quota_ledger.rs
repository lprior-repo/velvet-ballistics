//! `SharedQuotaLedger`, shared by the shards, with racing reserve and release.

#[cfg(test)]
use crate::quota::SharedQuotaLedger;
#[cfg(test)]
use loom::thread;
#[cfg(test)]
use vb_core::ids::TenantId;

#[test]
fn racing_reservations_never_pass_the_global_limit() {
    loom::model(|| {
        let ledger = SharedQuotaLedger::new();
        ledger.set_limits(10, 10).unwrap();
        ledger.reserve(None, 4).unwrap();
        let shards: Vec<_> = (1..=2)
            .map(|tenant| {
                let ledger = ledger.clone();
                thread::spawn(move || ledger.reserve(Some(TenantId::new(tenant)), 5).is_ok())
            })
            .collect();
        ledger.release(None, 4).unwrap();
        let granted = shards
            .into_iter()
            .map(|t| u64::from(t.join().unwrap()))
            .sum::<u64>();
        assert!(granted >= 1, "ten units fit one reservation at any time");
        assert_eq!(ledger.global_usage(), 5 * granted);
    });
}
