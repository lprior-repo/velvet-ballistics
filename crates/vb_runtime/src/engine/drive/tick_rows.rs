#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Most slot rows one node writes in a single drive step (reduce and loop nodes write three).
pub(crate) const SLOT_ROWS_MAX: usize = 3;

/// Worst-case evidence rows one drive unit adds: StepStarted, one extra completion or
/// failure row, the slot rows, and StepSucceeded. A failed unit writes fewer rows.
pub(crate) const ROWS_PER_UNIT: usize = 1 + 1 + SLOT_ROWS_MAX + 1;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (rows_used + worst_case <= limit),
))]
pub(crate) const fn may_start_step(rows_used: usize, limit: usize, worst_case: usize) -> bool {
    match limit.checked_sub(rows_used) {
        Some(room) => worst_case <= room,
        None => false,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if capacity <= room { capacity } else { room }),
))]
pub(crate) const fn tick_row_limit(capacity: usize, room: usize) -> usize {
    if capacity <= room { capacity } else { room }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if worst_case == 0 { 0 } else { limit / worst_case }),
))]
pub(crate) const fn units_within(limit: usize, worst_case: usize) -> usize {
    match limit.checked_div(worst_case) {
        Some(units) => units,
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(field: &str) -> Result<usize, String> {
        field.parse::<usize>().map_err(|error| error.to_string())
    }

    #[test]
    fn gate_admits_a_unit_only_when_its_worst_case_fits() {
        assert!(may_start_step(0, ROWS_PER_UNIT, ROWS_PER_UNIT));
        assert!(!may_start_step(1, ROWS_PER_UNIT, ROWS_PER_UNIT));
        assert!(!may_start_step(usize::MAX, 3072, ROWS_PER_UNIT));
        assert_eq!(units_within(3072, ROWS_PER_UNIT), 512);
        assert_eq!(units_within(0, ROWS_PER_UNIT), 0);
        assert_eq!(tick_row_limit(3072, 64), 64);
        assert_eq!(tick_row_limit(3072, usize::MAX), 3072);
    }

    /// Replays the TLC rows of specs/tla/TickRowBudget.tla through the production functions.
    /// `Start` rows are admitted units; `End` rows are ticks that stop before a unit.
    #[test]
    fn tick_row_budget_replays_tlc_rows() -> Result<(), String> {
        let fixture = include_str!("../../../tests/fixtures/tick_row_budget.txt");
        let mut starts = 0_usize;
        let mut ends = 0_usize;
        for row in fixture.lines() {
            let fields: Vec<&str> = row.split('|').collect();
            let [kind, limit, rows, units, after] = fields.as_slice() else {
                return Err(format!("malformed tick row: {row}"));
            };
            let (limit, rows, units, after) =
                (parse(limit)?, parse(rows)?, parse(units)?, parse(after)?);
            let budget = units_within(limit, ROWS_PER_UNIT);
            let admitted = may_start_step(rows, limit, ROWS_PER_UNIT) && units < budget;
            match *kind {
                "Start" => {
                    starts += 1;
                    if !admitted {
                        return Err(format!("production refuses a recorded unit: {row}"));
                    }
                    let added = after.checked_sub(rows).ok_or("rows shrank")?;
                    if added == 0 || added > ROWS_PER_UNIT || after > limit {
                        return Err(format!("recorded unit breaks the row bound: {row}"));
                    }
                }
                "End" => {
                    ends += 1;
                    if admitted {
                        return Err(format!("production admits a unit the tick ended on: {row}"));
                    }
                    if after > 8 {
                        return Err(format!("next tick room out of range: {row}"));
                    }
                }
                other => return Err(format!("unknown tick row kind {other}")),
            }
        }
        if starts == 0 || ends == 0 {
            return Err("fixture must contain starts and ends".into());
        }
        Ok(())
    }
}
