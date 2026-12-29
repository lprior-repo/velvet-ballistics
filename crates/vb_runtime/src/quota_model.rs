use super::{SharedQuotaLedger, TenantId};
use crate::RuntimeError;
use crate::test_assertions::TestResult as Case;
use std::{collections::BTreeSet, sync::Barrier};

const A: TenantId = TenantId::new(1);
const B: TenantId = TenantId::new(2);
const GLOBAL: &str = "global_quota_cost_units";
const TENANT: &str = "tenant_quota_cost_units";
const ROWS: &str = include_str!("../tests/fixtures/shared_quota.txt");
type State = [u64; 6];

fn state(raw: &str) -> Case<State> {
    let mut values = raw.split(',');
    let mut out = [0; 6];
    for field in &mut out {
        *field = match values.next() {
            Some("0") => 0,
            Some("1") => 1,
            Some("2") => 2,
            Some("3") => 3,
            _ => return Err(raw.to_owned().into()),
        };
    }
    let [a, b, n, total, _, _] = out;
    check_assert_eq!(values.next(), None);
    check_assert_eq!(total, a + b + n);
    Ok(out)
}

fn observe(ledger: &SharedQuotaLedger, expected: State) -> Case {
    let usage = ledger.usage();
    let a = usage.tenants().tenant_cost_usage(A)?;
    let b = usage.tenants().tenant_cost_usage(B)?;
    let entries = usage.tenants().tenant_entries();
    check_assert_eq!(entries.len(), usize::from(a > 0) + usize::from(b > 0));
    for &(id, cost) in entries {
        check_condition!(cost > 0 && ((id == A && cost == a) || (id == B && cost == b)));
    }
    let inner = ledger.lock();
    check_assert_eq!(
        [
            a,
            b,
            inner.untenanted_usage,
            usage.global_cost_usage(),
            inner.tenant_limit,
            inner.global_limit
        ],
        expected
    );
    Ok(())
}

fn response(code: &str) -> Case<Result<(), RuntimeError>> {
    Ok(match code {
        "Ok" => Ok(()),
        "UnderflowTenant" => Err(RuntimeError::ResourceAccountingUnderflow {
            resource: "quota_ledger",
        }),
        "UnderflowGlobal" => Err(RuntimeError::ResourceAccountingUnderflow { resource: GLOBAL }),
        _ => {
            let mut values = code.split(':');
            let resource = match values.next() {
                Some("QuotaTenant") => TENANT,
                Some("QuotaGlobal") => GLOBAL,
                _ => return Err(code.to_owned().into()),
            };
            let requested = values.next().ok_or("missing request")?.parse()?;
            let available = values.next().ok_or("missing limit")?.parse()?;
            check_assert_eq!(values.next(), None);
            Err(RuntimeError::ResourceQuotaExceeded {
                resource,
                requested,
                available,
            })
        }
    })
}

#[test]
fn quota_model_replays_tlc_ledger() -> Case {
    let mut inputs = BTreeSet::new();
    for line in ROWS.lines() {
        let mut fields = line.split('|');
        let [source, shard, op, who, x, y, result, target] =
            std::array::from_fn(|_| fields.next().unwrap_or(""));
        check_assert_eq!(fields.next(), None);
        let before = state(source)?;
        let after = state(target)?;
        let [a, b, n, _, tenant, global] = before;
        let first = SharedQuotaLedger::new();
        let second = first.clone();
        first.reserve(Some(A), a)?;
        second.reserve(Some(B), b)?;
        first.reserve(None, n)?;
        second.set_limits_unchecked(tenant, global);
        let selected = match shard {
            "1" => &first,
            "2" => &second,
            _ => return Err(line.into()),
        };
        observe(selected, before)?;
        let x: u64 = x.parse()?;
        let y = if y == "-" {
            None
        } else {
            Some(y.parse::<u64>()?)
        };
        check_condition!(
            inputs.insert((before, shard, op, who, x, y)),
            "duplicate input: {line}"
        );
        let actual = match (op, who, y) {
            ("SetLimits", "-", Some(limit)) if x <= 3 && limit <= 3 => {
                selected.set_limits(x, limit)
            }
            ("SetShardLimits", "-", Some(limit)) if x <= 3 && limit <= 3 => {
                selected.set_limits_unchecked(x, limit);
                Ok(())
            }
            ("Reserve" | "Release", "A" | "B" | "N", None) if x <= 2 => {
                let id = match who {
                    "A" => Some(A),
                    "B" => Some(B),
                    _ => None,
                };
                if op == "Reserve" {
                    selected.reserve(id, x)
                } else {
                    selected.release(id, x)
                }
            }
            _ => return Err(line.into()),
        };
        check_assert_eq!(actual, response(result)?, "{line}");
        if actual.is_err() || (y.is_none() && x == 0) {
            check_assert_eq!(before, after, "{line}");
        }
        observe(&first, after)?;
        observe(&second, after)?;
    }
    check_assert_eq!(inputs.len(), 20 * 4 * 4 * 2 * (2 * 3 * 3 + 2 * 4 * 4));
    Ok(())
}

#[test]
fn last_global_units_have_one_winner() -> Case {
    let ledger = SharedQuotaLedger::new();
    ledger.set_limits(3, 3)?;
    let other = ledger.clone();
    let ready = Barrier::new(2);
    let (left, right) = std::thread::scope(|scope| {
        let reserve = |shard: &SharedQuotaLedger, tenant| {
            ready.wait();
            shard.reserve(Some(tenant), 2)
        };
        let worker = scope.spawn(move || reserve(&other, B));
        (reserve(&ledger, A), worker.join())
    });
    let right = right.map_err(|_| "quota worker failed")?;
    let refused = Err(RuntimeError::ResourceQuotaExceeded {
        resource: GLOBAL,
        requested: 4,
        available: 3,
    });
    if left.is_ok() {
        check_assert_eq!(right, refused);
        observe(&ledger, [2, 0, 0, 2, 3, 3])
    } else {
        check_assert_eq!(left, refused);
        check_assert_eq!(right, Ok(()));
        observe(&ledger, [0, 2, 0, 2, 3, 3])
    }
}
