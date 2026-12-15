use super::*;
use std::collections::BTreeSet;
fn compare<A: std::fmt::Debug + PartialEq<B>, B: std::fmt::Debug>(
    actual: A,
    expected: B,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {actual:?}"))
    }
}

fn check_union(stream: &Stream, workers: u64, base: u64, count: u64) {
    assert_eq!((stream.base, stream.count), (base, count));
    assert_eq!(u64::try_from(stream.shards.len()), Ok(workers.min(count)));
    let mut unique = BTreeSet::new();
    let mut expected = (0..count).map(|offset| base.wrapping_add(offset));
    for shard in &stream.shards {
        assert!(shard.count > 0);
        for step in 0..shard.count {
            let seed = shard.seed.wrapping_add(step);
            assert_eq!(Some(seed), expected.next());
            assert!(unique.insert(seed), "duplicate seed {seed}");
        }
    }
    assert_eq!(expected.next(), None);
    assert_eq!(u64::try_from(unique.len()), Ok(count));
}

#[test]
fn release_intervals_are_independent() -> Result<(), String> {
    let plan = make_plan(4, 0, 4096, 0, 64)?;
    check_union(&plan.runtime, 4, 0, 4096);
    check_union(&plan.workflow, 4, 0, 64);
    let starts = |s: &Stream| s.shards.iter().map(|x| x.seed).collect::<Vec<_>>();
    compare(starts(&plan.runtime), [0, 1024, 2048, 3072])?;
    compare(starts(&plan.workflow), [0, 16, 32, 48])?;
    Ok(())
}

#[test]
fn wraps_inside_and_between_shards() -> Result<(), String> {
    for workers in [1, 3, 4, 7, 13, 322] {
        let plan = make_plan(workers, u64::MAX, 20_481, u64::MAX, 321)?;
        check_union(&plan.runtime, workers, u64::MAX, 20_481);
        check_union(&plan.workflow, workers, u64::MAX, 321);
    }
    Ok(())
}

#[test]
fn independent_bases_and_omitted_empty_shards() -> Result<(), String> {
    for count in 0..=15_u64 {
        for workers in 1..=18 {
            let other = 15_u64.saturating_sub(count);
            let base = u64::MAX.saturating_sub(3);
            let plan = make_plan(workers, base, count, 5, other)?;
            check_union(&plan.runtime, workers, base, count);
            check_union(&plan.workflow, workers, 5, other);
        }
    }
    let empty = make_plan(9, 0, 0, u64::MAX, 0)?;
    check_union(&empty.runtime, 9, 0, 0);
    check_union(&empty.workflow, 9, u64::MAX, 0);
    Ok(())
}

#[test]
fn limits_apply_before_partitioning() -> Result<(), String> {
    validate(&make_plan(2, 0, 2_000_000, 0, 8192)?)?;
    for (workers, runtime, workflow) in [
        (0, 0, 0),
        (65_537, 0, 0),
        (2, 2_000_001, 1),
        (2, 1, 8193),
        (65_536, u64::MAX, 0),
    ] {
        if let Ok(plan) = make_plan(workers, 0, runtime, 0, workflow) {
            return Err(format!(
                "accepted out-of-bounds plan for {} workers",
                plan.workers
            ));
        }
    }
    Ok(())
}

#[test]
fn reject_corrupt_worker_offset_seed_count_or_coverage() -> Result<(), String> {
    let valid = make_plan(4, 0, 4096, 0, 64)?;
    let mut missing = valid.clone();
    missing.workflow.shards.pop();
    compare(
        validate(&missing),
        Err::<(), String>("workflow stream expected 4 nonempty shards".into()),
    )?;
    let mutations: [fn(&mut Shard); 6] = [
        |s| s.worker = 0,
        |s| s.offset = 15,
        |s| s.offset = 17,
        |s| s.seed = 1024,
        |s| s.count = 0,
        |s| s.count = 17,
    ];
    for change in mutations {
        let mut corrupt = valid.clone();
        let shard = corrupt.workflow.shards.get_mut(1).ok_or("missing shard")?;
        change(shard);
        let Err(error) = validate(&corrupt) else {
            return Err(format!("accepted corrupted plan {corrupt:?}"));
        };
        compare(corrupt.to_json(), Err::<String, String>(error))?;
    }
    Ok(())
}

#[test]
fn reject_uneven_split_even_with_exact_union() -> Result<(), String> {
    let mut plan = make_plan(4, 0, 4096, 0, 64)?;
    let [first, second, ..] = plan.workflow.shards.as_mut_slice() else {
        return Err("missing workflow shards".into());
    };
    first.count = 15;
    second.offset = 15;
    second.seed = 15;
    second.count = 17;
    check_union(&plan.workflow, 4, 0, 64);
    compare(
        validate(&plan),
        Err::<(), String>("workflow stream expected 16 cases at shard 0".into()),
    )?;
    Ok(())
}

#[test]
fn manifest_has_lossless_decimal_strings_and_separate_environment_keys() -> Result<(), String> {
    let plan = make_plan(1, u64::MAX, 2, 3, 1)?;
    compare(
        plan.to_json()?,
        concat!(
            r#"{"schema":"vb-seeds-v1","workers":1,"streams":{"runtime":{"base":"18446744073709551615","count":"2","shards":["#,
            r#"{"worker":0,"offset":"0","env":{"VB_DST_SEED":"18446744073709551615","VB_DST_CASES":"2"}}]},"#,
            r#""workflow":{"base":"3","count":"1","shards":[{"worker":0,"offset":"0","env":{"VB_DST_SEED":"3","VB_DST_WORKFLOW_CASES":"1"}}]}}}"#
        ),
    )?;
    Ok(())
}
