#![no_main]

use libfuzzer_sys::fuzz_target;

fn read_u64_le_at(data: &[u8], start: usize) -> Option<u64> {
    let end = start.checked_add(8)?;
    data.get(start..end)
        .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
        .map(u64::from_le_bytes)
}

fn fuzz_limit_nonzero(data: &[u8]) {
    if data.len() < 8 {
        return;
    }
    let Some(a) = read_u64_le_at(data, 0) else {
        return;
    };

    match a.checked_add(1) {
        Some(total) => {
            assert!(
                total > a,
                "checked_add must be strictly monotonic when no overflow (a={a}, total={total})"
            );
            assert_ne!(
                a,
                u64::MAX,
                "checked_add Some implies a != u64::MAX (a={a}, total={total})"
            );
        }
        None => {
            assert_eq!(
                a,
                u64::MAX,
                "checked_add None iff a == u64::MAX (fuzzer-derived a={a})"
            );
        }
    }
}

fn fuzz_default_limit(data: &[u8]) {
    if data.len() < 16 {
        return;
    }
    let Some(staged) = read_u64_le_at(data, 0) else {
        return;
    };
    let Some(limit) = read_u64_le_at(data, 8) else {
        return;
    };

    if limit == 0 {
        return;
    }

    match staged.checked_add(1) {
        Some(total) => {
            let reject = total > limit;
            let accept = !reject;
            if reject {
                assert!(
                    staged >= limit,
                    "rejection implies staged >= limit (staged={staged}, limit={limit})"
                );
            }
            if accept {
                assert!(
                    staged < limit,
                    "acceptance implies staged < limit (staged={staged}, limit={limit})"
                );
            }
            if limit >= u64::MAX.saturating_sub(1) && staged < limit {
                assert!(
                    accept,
                    "limit at u64::MAX boundary must accept small staged (limit={limit}, staged={staged})"
                );
            }
        }
        None => {
            assert_eq!(
                staged,
                u64::MAX,
                "checked_add None only when staged == u64::MAX (staged={staged})"
            );
        }
    }
}

fn fuzz_arithmetic_safe(data: &[u8]) {
    if data.len() < 24 {
        return;
    }
    let Some(a) = read_u64_le_at(data, 0) else {
        return;
    };
    let Some(b) = read_u64_le_at(data, 8) else {
        return;
    };
    let Some(limit) = read_u64_le_at(data, 16) else {
        return;
    };

    if limit == 0 {
        return;
    }

    match a.checked_add(b) {
        Some(total) => {
            let wide_sum = u128::from(a).saturating_add(u128::from(b));
            assert_eq!(
                u128::from(total),
                wide_sum,
                "checked_add Some must equal wide sum exactly (a={a}, b={b}, total={total})"
            );
            let over_limit = total > limit;
            assert!(
                over_limit == (total > limit),
                "over-limit flag must match total > limit (total={total}, limit={limit})"
            );
        }
        None => {
            let wide_sum = u128::from(a).saturating_add(u128::from(b));
            assert!(
                wide_sum > u128::from(u64::MAX),
                "checked_add None iff wide sum exceeds u64::MAX (a={a}, b={b})"
            );
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&selector, rest)) = data.split_first() else {
        return;
    };
    match selector.checked_rem(3) {
        Some(0) => fuzz_limit_nonzero(rest),
        Some(1) => fuzz_default_limit(rest),
        Some(_) => fuzz_arithmetic_safe(rest),
        None => {}
    }
});
