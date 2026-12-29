use super::{
    MAX_VALUE_STORE_BYTES as CAP, RESOURCE, RunId, RuntimeError, RuntimeResult, ValueReservations,
};

use crate::test_assertions::TestResult;

fn charge(pool: &mut ValueReservations, run: RunId) -> RuntimeResult<()> {
    let total = pool.admit(run, CAP)?;
    pool.reserve_slot()?;
    pool.charge(run, CAP, total);
    Ok(())
}

// Pool units are fixed thirds of a run's maximum, independent of how much
// of the run's own store an Append consumes. Probe ownership as well as sum.
fn replay(before: u64, failed: bool, after: u64) -> TestResult {
    let mut pool = ValueReservations {
        limit: 2 * CAP,
        ..Default::default()
    };
    let subject = RunId::new(1);
    let peer = RunId::new(2);
    if before == 6 {
        charge(&mut pool, peer)?;
    }
    charge(&mut pool, subject)?;
    check_assert_eq!(pool.reserved, before * (CAP / 3));
    if failed {
        pool.release(subject)?;
        pool.release(subject)?;
    }
    check_assert_eq!(pool.reserved, after * (CAP / 3));
    check_assert_eq!(pool.runs.contains_key(&peer), before == 6);
    check_assert_eq!(pool.runs.contains_key(&subject), !failed);
    check_next_charge(&mut pool, after)?;
    Ok(())
}

fn check_next_charge(pool: &mut ValueReservations, after: u64) -> TestResult {
    let result = charge(pool, RunId::new(3));
    if after == 6 {
        check_assert_eq!(
            result,
            Err(RuntimeError::ResourceQuotaExceeded {
                resource: RESOURCE,
                requested: 3 * CAP,
                available: 2 * CAP,
            })
        );
        check_assert_eq!(pool.reserved, 2 * CAP);
    } else {
        result?;
        check_assert_eq!(pool.reserved, after * (CAP / 3) + CAP);
    }
    Ok(())
}

#[test]
fn value_pool_ownership_replays_tlc_edges() -> TestResult {
    let rows = include_str!("../../tests/fixtures/value_failure.txt");
    for row in rows.lines() {
        let fields: Vec<_> = row.split('|').collect();
        let [before, _, _, outcome, after] = fields.as_slice() else {
            return Err(row.into());
        };
        let failed = match *outcome {
            "Refused" => true,
            "Stored" => false,
            _ => return Err(row.into()),
        };
        replay(before.parse()?, failed, after.parse()?)?;
    }
    check_assert_eq!(rows.lines().count(), 16);
    Ok(())
}
