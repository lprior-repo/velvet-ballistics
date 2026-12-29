#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Most slot rows one node writes in a single drive step (reduce and loop nodes write three).
pub(crate) const SLOT_ROWS_MAX: usize = 3;

/// Worst-case evidence rows one drive unit adds: StepStarted, one extra completion or
/// failure row, the slot rows, and StepSucceeded. A failed unit writes fewer rows.
pub(crate) const ROWS_PER_UNIT: usize = 1 + 1 + SLOT_ROWS_MAX + 1;

/// Most rows one tick appends after its last unit, in the same batch: the resolved retry
/// timer, the failed attempt, the next ticket or schedule row, and its deadline.
pub(crate) const TRAILER_ROWS: usize = 4;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (rows_used + worst_case <= limit),
))]
#[cfg_attr(flux, flux_rs::sig(fn(rows_used: usize, limit: usize, worst_case: usize) -> bool[rows_used + worst_case <= limit]))]
pub(crate) const fn may_start_step(rows_used: usize, limit: usize, worst_case: usize) -> bool {
    match limit.checked_sub(rows_used) {
        Some(room) => worst_case <= room,
        None => false,
    }
}

/// Rows the units of one tick may use: what the evidence buffer holds and what the journal
/// takes once the trailer rows are set aside.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= capacity,
    out > 0 ==> out + trailer <= room,
    capacity + trailer <= room ==> out == capacity,
    trailer <= room < capacity + trailer ==> out == room - trailer,
))]
#[cfg_attr(flux, flux_rs::sig(fn(capacity: usize, room: usize, trailer: usize) -> usize{n: (room < trailer && n == 0) || (room >= trailer && n <= capacity && n + trailer <= room && (n == capacity || n + trailer == room))}))]
pub(crate) const fn tick_row_limit(capacity: usize, room: usize, trailer: usize) -> usize {
    match room.checked_sub(trailer) {
        Some(usable) if usable < capacity => usable,
        Some(_) => capacity,
        None => 0,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if worst_case == 0 { 0 } else { limit / worst_case }),
))]
#[cfg_attr(flux, flux_rs::sig(fn(limit: usize, worst_case: usize) -> usize{n: (worst_case == 0 && n == 0) || (worst_case > 0 && n == limit / worst_case)}))]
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
        assert_eq!(tick_row_limit(3072, 64, TRAILER_ROWS), 60);
        assert_eq!(tick_row_limit(3072, 3076, TRAILER_ROWS), 3072);
        assert_eq!(tick_row_limit(3072, 3075, TRAILER_ROWS), 3071);
        assert_eq!(tick_row_limit(3072, TRAILER_ROWS, TRAILER_ROWS), 0);
        assert_eq!(tick_row_limit(3072, 0, TRAILER_ROWS), 0);
        assert_eq!(tick_row_limit(3072, usize::MAX, TRAILER_ROWS), 3072);
    }

    /// Replays the TLC rows of specs/tla/TickRowBudget.tla through the production functions.
    /// `Start` rows are admitted units; `End` rows are ticks that stop before a unit.
    #[test]
    fn tick_row_budget_replays_tlc_rows() -> Result<(), String> {
        const EVIDENCE_CAPACITY: usize = 14;
        let fixture = include_str!("../../../tests/fixtures/tick_row_budget.txt");
        #[cfg(not(kani))]
        let observations =
            super::super::tick_room_observations().map_err(|error| error.to_string())?;
        let mut seen = [0_usize; 2];
        for row in fixture.lines() {
            let fields: Vec<&str> = row.split('|').collect();
            let [kind, room, rows, units, after] = fields.as_slice() else {
                return Err(format!("malformed tick row: {row}"));
            };
            let (room, rows, units, after) =
                (parse(room)?, parse(rows)?, parse(units)?, parse(after)?);
            let limit = tick_row_limit(EVIDENCE_CAPACITY, room, TRAILER_ROWS);
            let budget = units_within(limit, ROWS_PER_UNIT);
            let admitted = may_start_step(rows, limit, ROWS_PER_UNIT) && units < budget;
            #[cfg(not(kani))]
            {
                let &(cap, units_allowed) = observations
                    .get(room)
                    .ok_or_else(|| format!("missing queue room: {row}"))?;
                check_assert_eq!((cap, units_allowed), (limit, budget), "{row}");
                // End records remaining work. A positive remainder must mean the
                // installed cap or returned unit budget prevents another start.
                if *kind == "Start" || after > 0 {
                    let fits = rows
                        .checked_add(ROWS_PER_UNIT)
                        .is_some_and(|end| end <= cap);
                    check_assert_eq!(fits && units < units_allowed, *kind == "Start", "{row}");
                }
            }
            match *kind {
                "Start" => {
                    seen[0] += 1;
                    check_condition!(admitted, "production refuses a recorded unit: {row}");
                    check_condition!(after > rows && after - rows <= ROWS_PER_UNIT, "{row}");
                    check_condition!(
                        after + TRAILER_ROWS <= room,
                        "no room for the trailer: {row}"
                    );
                    check_condition!(after <= EVIDENCE_CAPACITY, "{row}");
                }
                // The last field is the work left: a tick ends for want of room or of work.
                "End" => {
                    seen[1] += 1;
                    check_condition!(!admitted || after == 0, "production admits a unit: {row}");
                }
                other => return Err(format!("unknown tick row kind {other}")),
            }
        }
        check_condition!(seen.iter().all(|count| *count > 0), "{seen:?}");
        Ok(())
    }
}
