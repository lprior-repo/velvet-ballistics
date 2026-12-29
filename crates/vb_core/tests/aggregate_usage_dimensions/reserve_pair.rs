use super::{Budget, Capacity, Error, ROOM, Usage, ZERO};

const RESOURCE: &str = "max_blob_bytes";

fn reserve_then_release(held: u64, request: u64, limit: u64, release: u64) -> Result<u64, Error> {
    let before = Usage {
        max_blob_bytes: held,
        ..Usage::default()
    };
    let reserved = before.try_add_budget(&Budget {
        max_blob_bytes: request,
        ..ZERO
    })?;
    reserved.fits_within(&Capacity {
        max_blob_bytes: limit,
        ..ROOM
    })?;
    let remaining = reserved.try_subtract_budget(&Budget {
        max_blob_bytes: release,
        ..ZERO
    })?;
    Ok(remaining.max_blob_bytes)
}

#[test]
fn cancelling_release_cannot_hide_reservation_overflow() {
    let max = u64::MAX;
    assert_eq!(reserve_then_release(max - 1, 1, max, max), Ok(0));
    assert_eq!(
        reserve_then_release(max, 1, max, 1),
        Err(Error::Overflow { resource: RESOURCE })
    );
}

#[test]
fn capacity_failure_precedes_release_underflow() {
    for held in [u64::from(u32::MAX), u64::MAX >> 1] {
        let release = held + 2;
        assert_eq!(
            reserve_then_release(held, 1, held, release),
            Err(Error::CapacityExceeded {
                resource: RESOURCE,
                requested: held + 1,
                available: held,
            })
        );
        assert_eq!(
            reserve_then_release(held, 1, held + 1, release),
            Err(Error::Underflow { resource: RESOURCE })
        );
    }
}
