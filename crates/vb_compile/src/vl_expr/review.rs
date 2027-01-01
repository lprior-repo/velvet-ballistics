//! Specialized affine evidence for the review Map, post-test loop and count fold.
//! This module checks one lexical template and never executes a workflow.
use super::proof::proves;
use crate::lattice::check_map;

#[cfg(test)]
mod tests;

type Checked<T> = Result<T, &'static str>;
const HEAD: &str = "wf v=1 name=reviews to=600s max_bytes=134217728 root=main
graph main input=jobs result=summary start=batch
node batch kind=map uses=[in.rows] sets=[answers]
  map mode=lane label=reviews max_items=";
const MIDDLE: &str = " tol_cnt=0 tol_pct=0
  items value=in.rows
  selector value=item
  batcher none
  processor graph=one
  sink collect
  ok set=[answers=res] next=total
  err on=[*] class=invalid next=stop
node total kind=succeed uses=[answers] sets=[]
  succeed out=fold(v.answers,0,ifelse(x,a+1,a))
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph one input=job result=decision start=check
node check kind=loop uses=[in] sets=[]
  loop max=";
const TAIL: &str = " init=in graph=advance until=(carry.approved) exhausted=return
  ok set=[] succeed=res.approved
  err on=[*] class=invalid next=stop
node stop kind=fail uses=[] sets=[]
  fail err=err.code cause=err.cause
graph advance input=job result=job start=step
node step kind=succeed uses=[in.i,in.rows] sets=[]
  succeed out={approved=or_default(get(in.rows,in.i),false),i=in.i+1,rows=in.rows}
";

/// Worst-case logical counts. No bytes, dispatch or scheduler costs are included.
#[derive(Debug, PartialEq, Eq)]
pub struct ReviewBounds {
    pub max_items: u32,
    pub concurrency: u32,
    pub rounds: u32,
    pub body_visits: u64,
    pub fold_steps: u64,
    pub iterations: u64,
}

/// Check a fixed review workflow under an authenticated input contract.
///
/// Assume at most N jobs with i=0, approved=false and exactly R Boolean rows.
/// The host must separately authorize exhaustion and enforce the input contract.
/// The budget covers body visits and successful fold steps only.
///
/// # Errors
/// Rejects different source, unsupported bounds, failed implications or excess work.
pub fn check_review(source: &str, iteration_budget: u64) -> Result<ReviewBounds, &'static str> {
    let (max_items, concurrency, rounds) = parameters(source)?;
    let fold_steps = u64::from(max_items);
    let body_visits = fold_steps
        .checked_mul(u64::from(rounds))
        .ok_or("E_OVERFLOW")?;
    let iterations = body_visits.checked_add(fold_steps).ok_or("E_OVERFLOW")?;
    if iterations > iteration_budget {
        return Err("E_WORK");
    }
    loop_step(i64::from(rounds))?;
    count_step(i64::from(max_items))?;
    prefix_step(max_items, rounds, body_visits, iterations)?;
    window(i64::from(concurrency))?;
    Ok(ReviewBounds {
        max_items,
        concurrency,
        rounds,
        body_visits,
        fold_steps,
        iterations,
    })
}

fn positive(text: &str) -> Checked<u32> {
    if text.len() > 10 || text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("E_SYNTAX");
    }
    text.parse().map_err(|_| "E_SYNTAX")
}

fn parameters(source: &str) -> Checked<(u32, u32, u32)> {
    if source.len() > 4096 {
        return Err("E_SIZE");
    }
    let inner = source
        .strip_prefix(HEAD)
        .and_then(|s| s.strip_suffix(TAIL))
        .ok_or("E_PROFILE")?;
    let (limits, rounds) = inner.split_once(MIDDLE).ok_or("E_PROFILE")?;
    let (items, lanes) = limits.split_once(" conc=").ok_or("E_PROFILE")?;
    let (n, c, r) = (positive(items)?, positive(lanes)?, positive(rounds)?);
    check_map(n, c)?;
    if !(1..=64).contains(&r) {
        return Err("E_LIMIT");
    }
    Ok((n, c, r))
}

// Columns: constant, k, i, next_k, next_i. The fixed body increments both.
// The entry facts k=i=0 come from the host contract and fresh loop counter.
fn loop_step(r: i64) -> Checked<()> {
    let last = r.checked_sub(1).ok_or("E_OVERFLOW")?;
    let rows = [
        vec![0, 1, -1, 0, 0],
        vec![0, -1, 1, 0, 0],
        vec![0, 1, 0, 0, 0],
        vec![last, -1, 0, 0, 0],
        vec![-1, -1, 0, 1, 0],
        vec![1, 1, 0, -1, 0],
        vec![-1, 0, -1, 0, 1],
        vec![1, 0, 1, 0, -1],
    ];
    proves(&[0, 0, 1, 0, 0], &rows, 1, &[(1, 1), (2, 1)])?;
    proves(&[last, 0, -1, 0, 0], &rows, 1, &[(0, 1), (3, 1)])?;
    proves(&[0, 0, 0, 1, -1], &rows, 1, &[(0, 1), (4, 1), (7, 1)])?;
    proves(&[0, 0, 0, -1, 1], &rows, 1, &[(1, 1), (5, 1), (6, 1)])?;
    proves(&[r, 0, 0, -1, 0], &rows, 1, &[(3, 1), (5, 1)])?;
    proves(&[-1, 0, 0, 1, 0], &rows, 1, &[(2, 1), (4, 1)])
}

// Columns: constant, k, count, delta. The seed is zero and delta is 0 or 1.
// Substitute next_count=count+delta, next_k=k+1 in both invariant bounds.
fn count_step(n: i64) -> Checked<()> {
    let last = n.checked_sub(1).ok_or("E_OVERFLOW")?;
    let rows = [
        vec![0, 0, 1, 0],
        vec![0, 1, -1, 0],
        vec![0, 0, 0, 1],
        vec![1, 0, 0, -1],
        vec![last, -1, 0, 0],
    ];
    proves(&[0, 0, 1, 1], &rows, 1, &[(0, 1), (2, 1)])?;
    proves(&[1, 1, -1, -1], &rows, 1, &[(1, 1), (3, 1)])?;
    proves(&[n, 0, -1, -1], &rows, 1, &[(1, 1), (3, 1), (4, 1)])
}

// Columns: constant, prefix, visits, next job cost. Start with prefix=visits=0.
// The loop gives 1 <= cost <= R. Count any processed jobs regardless of finish order.
fn prefix_step(n: u32, rounds: u32, visits: u64, total: u64) -> Checked<()> {
    let r = i64::from(rounds);
    let last = i64::from(n).checked_sub(1).ok_or("E_OVERFLOW")?;
    let bound = i64::try_from(visits).map_err(|_| "E_OVERFLOW")?;
    let work = i64::try_from(total).map_err(|_| "E_OVERFLOW")?;
    let rows = [
        vec![0, r, -1, 0],
        vec![r, 0, 0, -1],
        vec![last, -1, 0, 0],
        vec![0, -1, 1, 0],
        vec![-1, 0, 0, 1],
    ];
    proves(&[r, r, -1, -1], &rows, 1, &[(0, 1), (1, 1)])?;
    proves(&[-1, -1, 1, 1], &rows, 1, &[(3, 1), (4, 1)])?;
    proves(
        &[bound, 0, -1, -1],
        &rows,
        1,
        &[(0, 1), (1, 1), (2, rounds)],
    )?;
    let extra = rounds.checked_add(1).ok_or("E_OVERFLOW")?;
    let rest = work.checked_sub(1).ok_or("E_OVERFLOW")?;
    proves(&[rest, -1, -1, -1], &rows, 1, &[(0, 1), (1, 1), (2, extra)])
}

// Columns: constant, live, buffered, launches, completions, retirements.
// This family requires a reorder window of C and validates the B7 count invariant.
fn window(c: i64) -> Checked<()> {
    let rows = [
        vec![c, -1, -1, -1, 0, 0],
        vec![0, 1, 0, 1, -1, 0],
        vec![0, 0, 1, 0, 1, -1],
        vec![0, 0, 0, 0, 0, 1],
    ];
    proves(&[c, -1, -1, -1, 0, 1], &rows, 1, &[(0, 1), (3, 1)])?;
    proves(&[c, -1, 0, -1, 1, 0], &rows, 1, &[(0, 1), (2, 1), (3, 1)])?;
    proves(&[c, 0, -1, 0, -1, 1], &rows, 1, &[(0, 1), (1, 1), (3, 1)])
}
pub mod compact;
