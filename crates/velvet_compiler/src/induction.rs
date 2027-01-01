//! D7 induction on integer-valued affine sites. Only the compiler supplies sites.
//! A certificate author may suggest rows, never contexts, updates or exit goals.
//! State variables use ±i64::MAX. The caller checks source correspondence and evaluation intermediates.
use crate::{Check, Proof, need};
mod law;
mod shape;
#[cfg(test)]
mod tests;
mod wire;

pub type Row = Vec<i64>;
pub type Rows = Vec<Row>;
const BAD: &str = "E_INVARIANT";
const SIZE: &str = "E_LIMIT";
const RANGE: &str = "E_OVERFLOW";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Point {
    Acc,
    Entry,
    Head,
    Returned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub address: [u32; 3],
    pub point: Point,
}

#[derive(Clone, Debug)]
pub struct Invariant {
    pub key: Key,
    pub variables: Vec<String>,
    pub rows: Rows,
}

#[derive(Clone, Debug)]
pub enum Outcome {
    /// Simultaneous assignments, one affine expression per variable.
    Continue(Rows),
    /// Every assertion must follow in this branch.
    Exit(Rows),
}

#[derive(Clone, Debug)]
pub struct Site {
    pub key: Key,
    pub variables: Vec<String>,
    /// One conjunction per incoming context. No invariant is assumed here.
    pub bases: Vec<Rows>,
    /// Required for continuations. A join is acyclic and has no rank.
    pub rank: Option<Row>,
    /// First nonnegative guard wins. The fallback covers all remaining inputs.
    pub cases: Vec<(Row, Outcome)>,
    pub fallback: Outcome,
}

#[derive(Debug)]
pub struct Certificate {
    pub proof: Proof,
    pub wire: Vec<u8>,
}

pub fn prove(sites: &[Site], table: &[Invariant], fuel: i64) -> Check<Certificate> {
    need(
        (1..=65536).contains(&sites.len()) && sites.len() == table.len(),
        SIZE,
    )?;
    let mut proof = Proof::new(fuel)?;
    let mut previous = None;
    for (site, inv) in sites.iter().zip(table) {
        need(previous.is_none_or(|key| key < site.key), BAD)?;
        check(site, inv, &mut proof)?;
        previous = Some(site.key);
    }
    let wire = wire::encode(table, &proof)?;
    proof.debit(wire.len())?;
    Ok(Certificate { proof, wire })
}

pub fn verify(sites: &[Site], table: &[Invariant], fuel: i64, wire: &[u8]) -> Check<()> {
    need(wire.len() <= 16_777_216, SIZE)?;
    let canonical = prove(sites, table, fuel)?;
    need(wire == canonical.wire, "E_EVIDENCE")
}

fn validate(rows: &[Row], width: usize) -> Check<()> {
    need(rows.len() <= 256, SIZE)?;
    need(rows.iter().all(|row| row.len() == width), BAD)
}

fn check(site: &Site, inv: &Invariant, p: &mut Proof) -> Check<()> {
    shape::scope(site)?;
    let vars = &site.variables;
    need(site.key == inv.key && (1..=64).contains(&vars.len()), BAD)?;
    need(
        vars.iter()
            .all(|v| (1..=1024).contains(&v.len()) && v.is_ascii()),
        BAD,
    )?;
    need(
        vars.windows(2).all(|v| v.first() < v.last()) && inv.variables == *vars,
        BAD,
    )?;
    need(
        (1..=256).contains(&site.bases.len()) && !inv.rows.is_empty(),
        BAD,
    )?;
    let width = vars.len().checked_add(1).ok_or(SIZE)?;
    validate(&inv.rows, width)?;
    shape::relevant(&inv.rows)?;
    p.debit(width.checked_mul(inv.rows.len()).ok_or(SIZE)?)?;
    for base in &site.bases {
        validate(base, width)?;
        let context: Vec<_> = base.iter().map(Vec::as_slice).collect();
        shape::base(width, &context, p)?;
        for row in &inv.rows {
            p.goal("inv.init", &context, row)?;
        }
    }
    need(site.cases.len() <= 256, SIZE)?;
    let mut context = inv.rows.clone();
    let mut loops = false;
    let mut exits = false;
    for (guard, outcome) in &site.cases {
        need(guard.len() == width && context.len() < 256, BAD)?;
        context.push(guard.clone());
        branch(site, inv, outcome, &context, p)?;
        loops |= matches!(outcome, Outcome::Continue(_));
        exits |= matches!(outcome, Outcome::Exit(_));
        *context.last_mut().ok_or(BAD)? = complement(guard)?;
    }
    branch(site, inv, &site.fallback, &context, p)?;
    loops |= matches!(site.fallback, Outcome::Continue(_));
    exits |= matches!(site.fallback, Outcome::Exit(_));
    need(exits && loops == site.rank.is_some(), BAD)?;
    need(!loops || site.key.point != Point::Entry, BAD)
}

// Negate r >= 0 over integers, including MIN and MAX constant endpoints.
fn complement(row: &[i64]) -> Check<Row> {
    let (c, terms) = row.split_first().ok_or(BAD)?;
    let mut out = vec![law::negate(*c, true).ok_or(RANGE)?];
    for x in terms {
        out.push(law::negate(*x, false).ok_or(RANGE)?);
    }
    Ok(out)
}

fn branch(site: &Site, inv: &Invariant, out: &Outcome, rows: &[Row], p: &mut Proof) -> Check<()> {
    let context: Vec<_> = rows.iter().map(Vec::as_slice).collect();
    let width = site.variables.len().checked_add(1).ok_or(SIZE)?;
    match out {
        Outcome::Exit(post) => {
            need(!post.is_empty(), BAD)?;
            validate(post, width)?;
            for row in post {
                p.goal("inv.exit", &context, row)?;
            }
        }
        Outcome::Continue(updates) => {
            let rank = site.rank.as_ref().ok_or(BAD)?;
            need(
                rank.len() == width && updates.len() == site.variables.len(),
                BAD,
            )?;
            validate(updates, width)?;
            for update in updates {
                shape::bounds(update, &context, p)?;
            }
            let next = substitute(rank, updates, p)?;
            p.goal("inv.rank.nonnegative", &context, &next)?;
            let mut progress = Vec::with_capacity(width);
            for (i, (&now, after)) in rank.iter().zip(next).enumerate() {
                let c = law::progress(now, after, i == 0).ok_or(RANGE)?;
                progress.push(i64::try_from(c).map_err(|_| RANGE)?);
            }
            p.goal("inv.rank.descends", &context, &progress)?;
            for row in &inv.rows {
                let goal = substitute(row, updates, p)?;
                p.goal("inv.preserve", &context, &goal)?;
            }
        }
    }
    Ok(())
}

fn substitute(row: &[i64], updates: &[Row], p: &mut Proof) -> Check<Row> {
    p.debit(row.len().checked_mul(updates.len()).ok_or(SIZE)?)?;
    let (c, factors) = row.split_first().ok_or(BAD)?;
    need(factors.len() == updates.len(), BAD)?;
    let mut out = vec![0_i128; row.len()];
    *out.first_mut().ok_or(BAD)? = i128::from(*c);
    for (&factor, update) in factors.iter().zip(updates) {
        for (value, &coefficient) in out.iter_mut().zip(update) {
            *value = law::sum(*value, factor, coefficient).ok_or(RANGE)?;
        }
    }
    out.into_iter()
        .map(|v| i64::try_from(v).map_err(|_| RANGE))
        .collect()
}

pub(crate) fn counting(limit: i64) -> Check<(Site, Invariant)> {
    need(limit > 0, BAD)?;
    let key = Key {
        address: [0; 3],
        point: Point::Head,
    };
    let variables = vec!["$k".to_owned()];
    let upper = vec![limit, -1];
    let test = vec![limit.checked_sub(1).ok_or(RANGE)?, -1];
    let site = Site {
        key,
        variables: variables.clone(),
        bases: vec![vec![vec![0, 1], vec![0, -1]]],
        rank: Some(upper.clone()),
        cases: vec![(test, Outcome::Continue(vec![vec![1, 1]]))],
        fallback: Outcome::Exit(vec![upper.clone()]),
    };
    Ok((
        site,
        Invariant {
            key,
            variables,
            rows: vec![vec![0, 1], upper],
        },
    ))
}

/// Derive the counting invariant internally for compiler-generated loops.
pub fn counter(limit: i64, proof: &mut Proof) -> Check<()> {
    let (site, inv) = counting(limit)?;
    check(&site, &inv, proof)
}

/// Read suggested invariants from a C1 D7 artifact and check every byte against
/// fresh generation. The caller pins the ordered site list independently.
pub fn verify_wire(sites: &[Site], fuel: i64, wire: &[u8]) -> Check<()> {
    need(i64::try_from(wire.len()).is_ok_and(|n| n <= fuel), "E_FUEL")?;
    let table = wire::decode(sites, wire)?;
    verify(sites, &table, fuel, wire)
}
