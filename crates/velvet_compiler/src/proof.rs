pub(crate) mod coverage;
pub(crate) mod policy;
use crate::{Check, need};
mod audit;
mod kernel;
mod search;
mod wire;
#[derive(Debug)]
pub struct Proof {
    pub(crate) delay_s: i64,
    pub(crate) absolute_wait: bool,
    pub(crate) timeout_s: i64,
    fuel: i64,
    entries: Vec<Goal>,
    trace: Vec<u8>,
    cells: usize,
}
#[derive(Debug)]
struct Goal {
    rows: Vec<Vec<i64>>,
    goal: Vec<i64>,
    scale: u32,
    weights: Vec<(u32, u32)>,
}
impl Proof {
    pub fn new(fuel: i64) -> Check<Self> {
        need(fuel > 0, "E_FUEL")?;
        Ok(Self {
            fuel,
            delay_s: 0,
            absolute_wait: false,
            timeout_s: 0,
            entries: Vec::new(),
            trace: Vec::new(),
            cells: 0,
        })
    }
    pub fn fuel(&self) -> i64 {
        self.fuel
    }
    pub fn count(&self) -> usize {
        self.entries.len()
    }
    pub fn debit(&mut self, n: usize) -> Check<()> {
        if n > 0 {
            self.fuel = policy::spend(self.fuel, i64::try_from(n).map_err(|_| "E_FUEL")?)
                .ok_or("E_FUEL")?;
        }
        Ok(())
    }
    pub fn note(&mut self, label: &str, detail: &str) -> Check<()> {
        for s in [label, detail] {
            let n = u32::try_from(s.len()).map_err(|_| "E_SIZE")?;
            let amount = s.len().checked_add(4).ok_or("E_SIZE")?;
            self.debit(amount)?;
            need(
                self.trace
                    .len()
                    .checked_add(amount)
                    .is_some_and(|n| n <= 8_388_608),
                "E_SIZE",
            )?;
            self.trace.extend(n.to_be_bytes());
            self.trace.extend(s.as_bytes());
        }
        Ok(())
    }
    pub fn goal(&mut self, label: &str, rows: &[&[i64]], goal: &[i64]) -> Check<()> {
        need(
            self.entries.len() < 65536 && (1..=65).contains(&goal.len()) && rows.len() <= 256,
            "E_LIMIT",
        )?;
        need(rows.iter().all(|r| r.len() == goal.len()), "E_WIDTH")?;
        self.note("goal", label)?;
        let cells = rows
            .len()
            .checked_add(1)
            .and_then(|n| n.checked_mul(goal.len()))
            .ok_or("E_SIZE")?;
        self.cells = self.cells.checked_add(cells).ok_or("E_SIZE")?;
        need(self.cells <= 1_048_576, "E_SIZE")?;
        let mut rows: Vec<_> = rows.iter().map(|r| r.to_vec()).collect();
        rows.sort_unstable();
        rows.dedup();
        let (scale, weights) = search::solve(&rows, goal, self)?;
        kernel::proves(goal, &rows, scale, &weights)?;
        self.entries.push(Goal {
            rows,
            goal: goal.to_vec(),
            scale,
            weights,
        });
        Ok(())
    }
    pub fn rank(&mut self, label: &str, n: i64) -> Check<()> {
        need(n >= 1, "E_RANK")?;
        let rows: &[&[i64]] = &[
            &[0, 1, 0],
            &[n.checked_sub(1).ok_or("E_RANGE")?, -1, 0],
            &[-1, -1, 1],
            &[1, 1, -1],
        ];
        for g in [[n, 0, -1], [-1, -1, 1], [0, 0, 1]] {
            self.goal(label, rows, &g)?;
        }
        Ok(())
    }
    pub fn linear(&mut self, n: i64, lo: i64, hi: i64, d: i64, e: i64) -> Check<()> {
        need(n >= 0 && lo <= hi && d <= e, "E_RANGE")?;
        if n == 0 {
            return Ok(());
        }
        let l = lo.checked_neg().ok_or("E_OVERFLOW")?;
        let m = d.checked_neg().ok_or("E_OVERFLOW")?;
        let base: &[&[i64]] = &[&[0, 1, 0], &[0, -1, 0], &[l, 0, 1], &[hi, 0, -1]];
        self.goal("base.lo", base, &[l, m, 1])?;
        self.goal("base.hi", base, &[hi, e, -1])?;
        let step: &[&[i64]] = &[
            &[l, m, 1, 0],
            &[hi, e, -1, 0],
            &[m, 0, 0, 1],
            &[e, 0, 0, -1],
            &[n.checked_sub(1).ok_or("E_RANGE")?, -1, 0, 0],
            &[0, 1, 0, 0],
        ];
        self.goal(
            "step.lo",
            step,
            &[l.checked_add(m).ok_or("E_RANGE")?, m, 1, 1],
        )?;
        self.goal(
            "step.hi",
            step,
            &[hi.checked_add(e).ok_or("E_RANGE")?, e, -1, -1],
        )?;
        self.rank("linear.rank", n)
    }
}
pub(crate) use wire::blob;

impl Proof {
    // The child's allowance includes its own statement and evidence framing,
    // even though its obligations are subsequently flattened into the parent.
    pub(crate) fn import(
        &mut self,
        mut child: Self,
        limit: i64,
        source: usize,
        policy: usize,
    ) -> Check<()> {
        let mut size = 57usize; // 5-byte version, four i64 counters and five u32 lengths
        for n in [
            source,
            policy,
            child.trace.len(),
            child.goals()?.len(),
            child.affine()?.len(),
        ] {
            size = size.checked_add(n).ok_or("E_SIZE")?;
        }
        need(size <= 33_554_432, "E_SIZE")?;
        child.debit(size)?;
        let used = limit.checked_sub(child.fuel()).ok_or("E_FUEL")?;
        self.debit(usize::try_from(used).map_err(|_| "E_FUEL")?)?;
        self.cells = self.cells.checked_add(child.cells).ok_or("E_SIZE")?;
        need(self.cells <= 1_048_576, "E_SIZE")?;
        need(
            self.entries
                .len()
                .checked_add(child.entries.len())
                .is_some_and(|n| n <= 65536),
            "E_SIZE",
        )?;
        need(
            self.trace
                .len()
                .checked_add(child.trace.len())
                .is_some_and(|n| n <= 8_388_608),
            "E_SIZE",
        )?;
        self.delay_s = self
            .delay_s
            .checked_add(child.delay_s)
            .ok_or("E_OVERFLOW")?;
        self.absolute_wait |= child.absolute_wait;
        self.timeout_s = self.timeout_s.max(child.timeout_s);
        self.trace.extend(child.trace);
        self.entries.extend(child.entries);
        Ok(())
    }
}
