//! Conditional host envelope. The independent host must substantiate every rate.
//! This is a static reservation, never a capability or a measured performance claim.
use crate::{Check, Cost, Json, Proof, compile, need, proof};

#[derive(Debug)]
pub struct Envelope {
    pub layout: Layout,
    pub memory: i64,
    pub journal: i64,
    pub elapsed_us: i64,
    pub proof: Proof,
    pub bytes: Vec<u8>,
}

fn value(j: &Json, k: &str) -> Check<i64> {
    let n = j.key(k)?.int()?;
    need(n > 0, "E_PRICE")?;
    Ok(n)
}
fn reserve(p: &mut Proof, n: i64, price: i64, available: i64, used: &mut i64) -> Check<()> {
    need(price <= i64::from(u32::MAX) && n >= 0, "E_PRICE")?;
    let amount = n.checked_mul(price).ok_or("E_OVERFLOW")?;
    need(proof::policy::fits(*used, amount, available), "E_RESERVE")?;
    let room = available.checked_sub(*used).ok_or("E_RESERVE")?;
    p.goal(
        "reserve",
        &[&[0, 1], &[n, -1]],
        &[room, price.checked_neg().ok_or("E_OVERFLOW")?],
    )?;
    *used = used.checked_add(amount).ok_or("E_OVERFLOW")?;
    Ok(())
}

use crate::reservation::{self, Segment};

#[derive(Debug)]
pub struct Layout {
    pub memory: [Segment; 5],
    pub journal: [Segment; 3],
    pub time: [Segment; 3],
}

fn dimension<const N: usize>(
    j: &Json,
    p: &mut Proof,
    limit: i64,
    items: [(i64, &str); N],
) -> Check<([Segment; N], i64)> {
    let mut used = 0_i64;
    let mut regions = Vec::with_capacity(N);
    for (count, name) in items {
        let price = if name == "fixed_us" {
            1
        } else {
            value(j, name)?
        };
        let s = reservation::segment(used, count, price, limit).ok_or("E_RESERVE")?;
        reserve(p, count, price, limit, &mut used)?;
        need(used == s.end, "E_RESERVE")?;
        regions.push(s);
    }
    Ok((regions.try_into().map_err(|_| "E_RESERVE")?, used))
}

fn budget(j: &Json, t: Cost, seconds: i64, p: &mut Proof) -> Check<(Layout, i64, i64, i64)> {
    let mem = value(j, "memory")?;
    let disk = value(j, "journal")?;
    let deadline = seconds.checked_mul(1_000_000).ok_or("E_OVERFLOW")?;
    let (memory, bytes) = dimension(
        j,
        p,
        mem,
        [
            (1, "base_bytes"),
            (t.lanes, "lane_bytes"),
            (t.space, "byte_factor"),
            (t.work, "work_bytes"),
            (t.sends, "intent_bytes"),
        ],
    )?;
    let (journal, rows) = dimension(
        j,
        p,
        disk,
        [
            (1, "journal_header"),
            (t.work, "journal_per_work"),
            (t.sends, "journal_per_send"),
        ],
    )?;
    let fixed = fixed_us(j, p)?;
    let (time, elapsed) = dimension(
        j,
        p,
        deadline,
        [
            (fixed, "fixed_us"),
            (t.work, "work_us"),
            (t.sends, "send_us"),
        ],
    )?;
    need(
        reservation::five(&memory, bytes, mem)
            && reservation::three(&journal, rows, disk)
            && reservation::three(&time, elapsed, deadline),
        "E_PARTITION",
    )?;
    Ok((
        Layout {
            memory,
            journal,
            time,
        },
        bytes,
        rows,
        elapsed,
    ))
}

/// Check an independent price contract against freshly derived orchestration counts.
/// Rates include restart, cancellation and cleanup costs. No rates are inferred.
pub fn assure(source: &str, host: &str, prices: &str) -> Check<Envelope> {
    let mut e = compile(source, host)?;
    let j = Json::parse(prices)?;
    j.keys(&[
        "profile",
        "memory",
        "journal",
        "base_bytes",
        "lane_bytes",
        "byte_factor",
        "work_bytes",
        "intent_bytes",
        "journal_header",
        "journal_per_work",
        "journal_per_send",
        "start_stop_us",
        "work_us",
        "send_us",
    ])?;
    need(j.key("profile")?.text()? == "vl-envelope-1", "E_PROFILE")?;
    let seconds = crate::plan::header(source.lines().next().ok_or("E_HEADER")?)?.0;
    let (layout, memory, journal, elapsed_us) = budget(&j, e.cost, seconds, &mut e.proof)?;
    let mut bytes = b"VLENV1".to_vec();
    proof::blob(&mut bytes, e.bytes())?;
    proof::blob(&mut bytes, prices.as_bytes())?;
    for n in [memory, journal, elapsed_us] {
        bytes.extend(n.to_be_bytes());
    }
    proof::blob(&mut bytes, &e.proof.goals()?)?;
    proof::blob(&mut bytes, &e.proof.affine()?)?;
    e.proof.debit(bytes.len())?;
    Ok(Envelope {
        layout,
        memory,
        journal,
        elapsed_us,
        proof: e.proof,
        bytes,
    })
}

fn fixed_us(j: &Json, p: &Proof) -> Check<i64> {
    need(!p.absolute_wait, "E_CLOCK_ORIGIN")?;
    let timeout = p.timeout_s.checked_mul(1_000_000).ok_or("E_OVERFLOW")?;
    need(value(j, "send_us")? >= timeout, "E_SEND_TIME")?;
    let start = value(j, "start_stop_us")?;
    need(u32::try_from(start).is_ok(), "E_PRICE")?;
    p.delay_s
        .checked_mul(1_000_000)
        .and_then(|n| n.checked_add(start))
        .ok_or("E_OVERFLOW")
}
