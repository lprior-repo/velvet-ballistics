use super::{RunId, Shard, ShardConfig, StepIdx, Submission};
use crate::frame_pool::FramePool;
use crate::shard::types::ShardCommandQueue;
use vb_core::{errors::CoreError, frame::RunFrame};

type Check = Result<(), Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(71);
const PEER: RunId = RunId::new(72);

fn pool_edge(op: &str, n: usize, cache: usize, expected: (usize, usize)) -> Check {
    let mut pool = FramePool::new(2, 1, 2)?;
    let mut held = Vec::new();
    let fresh = 2_usize
        .checked_sub(n)
        .and_then(|v| v.checked_add(cache))
        .ok_or("invalid initial stock")?;
    for _ in 0..fresh {
        held.push(pool.take(PEER, StepIdx::ZERO)?);
    }
    for _ in 0..cache {
        pool.release(held.pop().ok_or("missing seed frame")?);
    }
    check_assert_eq!((pool.available(), pool.idle()), (n, cache));
    match op {
        "Take" if n == 0 => check_condition!(matches!(
            pool.take(RUN, StepIdx::new(1)),
            Err(CoreError::AllocationFailed)
        )),
        "Take" => check_assert_eq!(pool.take(RUN, StepIdx::new(1))?.run_id(), RUN),
        "Release" if n < 2 => pool.release(held.pop().ok_or("missing held frame")?),
        "Release" => pool.release(RunFrame::new(RUN, StepIdx::ZERO, 2, 1)?),
        "WrongShape" => pool.release(RunFrame::new(RUN, StepIdx::ZERO, 2, 2)?),
        _ => return Err("unknown pool action".into()),
    }
    check_assert_eq!((pool.available(), pool.idle()), expected);
    Ok(())
}

fn dequeue(n: u32, expected: u32) -> Check {
    let queue = ShardCommandQueue::new(4)?;
    let case = Submission::new("Submit")?;
    for _ in 0..n {
        queue.enqueue(case.command(RUN)?)?;
    }
    if n > 0 {
        queue.enqueue(case.command(PEER)?)?;
    }
    check_assert_eq!(queue.pop().is_some(), n > 0);
    check_assert_eq!(queue.pending_for(RUN), expected);
    check_assert_eq!(queue.holds_submission_of(RUN), expected > 0);
    check_assert_eq!(queue.holds_submission_of(PEER), n > 0);
    for _ in 0..expected {
        check_condition!(queue.pop().is_some());
    }
    check_condition!(!queue.holds_submission_of(RUN));
    check_assert_eq!(queue.holds_submission_of(PEER), n > 0);
    Ok(())
}

#[test]
fn admission_stock_replays_tlc_edges() -> Check {
    let rows = include_str!("../../tests/fixtures/admission_stock.txt");
    check_assert_eq!(rows.lines().count(), 24);
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [op, n, cache, left, idle] = fields.as_slice() else {
            return Err(row.into());
        };
        match *op {
            "Dequeue" => dequeue(n.parse()?, left.parse()?)?,
            "CheckIn" | "CheckOut" => {
                let mut shard = Shard::new(ShardConfig::default())?;
                shard.checked_out_run_insert(PEER)?;
                if *n == "1" {
                    shard.checked_out_run_insert(RUN)?;
                }
                if *op == "CheckOut" {
                    shard.checked_out_run_insert(RUN)?;
                } else {
                    shard.checked_out_run_remove(RUN);
                }
                check_assert_eq!(shard.checked_out_run_contains(RUN), *left == "1");
                check_condition!(shard.checked_out_run_contains(PEER));
                check_assert_eq!(
                    shard.checked_out_run_iter().count(),
                    left.parse::<usize>()?.saturating_add(1)
                );
            }
            _ => pool_edge(
                op,
                n.parse()?,
                cache.parse()?,
                (left.parse()?, idle.parse()?),
            )?,
        }
    }
    Ok(())
}
