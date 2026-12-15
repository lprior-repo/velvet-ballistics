//! Replay the idle-state projection of ShardReservations.tla through the public shard API.
//! A successful submit spans both Reserve and Persist. Each edge starts on a fresh shard.
use super::{
    AggregateReservation, AggregateResourceBudget, AggregateResourceCapacity, CompiledWorkflow,
    RunId, RuntimeError, RuntimePolicy, Shard, ShardConfig, TestResult, cancel, capacity,
    check_submission_trace, compare, submit, workflow_with_retries,
};
use std::collections::BTreeSet;

#[path = "recovery_matrix.rs"]
mod recovery_matrix;

const MATRIX: &str = include_str!("../fixtures/shard_reservations.txt");
const STEP_UNIT: u64 = 32_768;

// (adjust bit, active runs, cost, step units) in the same order as the TLC exporter.
const LIMITS: [(u8, u8, u8, u8); 8] = [
    (1, 1, 2, 2),
    (2, 1, 2, 6),
    (4, 1, 6, 2),
    (8, 1, 6, 6),
    (16, 3, 2, 2),
    (32, 3, 2, 6),
    (64, 3, 6, 2),
    (128, 3, 6, 6),
];

fn steps(units: u8) -> TestResult<u64> {
    Ok(u64::from(units)
        .checked_mul(STEP_UNIT)
        .ok_or("step overflow")?)
}

fn limits(runs: u8, cost: u8, units: u8) -> TestResult<AggregateResourceCapacity> {
    Ok(AggregateResourceCapacity {
        max_active_runs: u64::from(runs),
        max_cost_units: u64::from(cost),
        ..capacity(steps(units)?)
    })
}

struct Actor {
    bit: u8,
    workflow: CompiledWorkflow,
    reservation: AggregateReservation,
}

impl Actor {
    fn new(bit: u8, id: u8, retries: u16) -> TestResult<Self> {
        let workflow = workflow_with_retries(retries, id)?;
        let requested = AggregateResourceBudget::from_workflow(&workflow)?;
        compare(requested.max_cost_units, u64::from(id))?;
        compare(u64::from(requested.max_steps_executable), STEP_UNIT)?;
        let run = RunId::new(u64::from(id));
        Ok(Self {
            bit,
            workflow,
            reservation: AggregateReservation { run, requested },
        })
    }
}

struct Projection {
    actors: [Actor; 3],
    owners: u8,
    cap: AggregateResourceCapacity,
}

impl Projection {
    fn cost(&self, owners: u8) -> TestResult<u64> {
        let mut total = 0_u64;
        for actor in &self.actors {
            if owners & actor.bit != 0 {
                total = total
                    .checked_add(actor.reservation.requested.max_cost_units)
                    .ok_or("cost overflow")?;
            }
        }
        Ok(total)
    }

    fn check(&self, shard: &Shard, owners: u8, cap: AggregateResourceCapacity) -> TestResult {
        for actor in &self.actors {
            let expected = (owners & actor.bit != 0).then_some(actor.reservation);
            compare(shard.aggregate_reservation(actor.reservation.run), expected)?;
        }
        let cost = self.cost(owners)?;
        let status = shard.status();
        let usage = status.active_usage;
        compare(status.command_queue_depth, 0)?;
        compare(status.aggregate_capacity, Some(cap))?;
        compare(status.active_runs, usize::try_from(owners.count_ones())?)?;
        compare(usage.max_active_runs, u64::from(owners.count_ones()))?;
        compare(
            usage.max_steps_executable,
            steps(u8::try_from(owners.count_ones())?)?,
        )?;
        compare(usage.max_cost_units, cost)?;
        compare(shard.global_cost_usage(), cost)?;
        compare(shard.usage_snapshot().aggregate, usage)
    }

    fn fresh(&self) -> TestResult<Shard> {
        let mut shard = Shard::new(ShardConfig {
            max_active_runs: 4,
            command_queue_capacity: 16,
            trace_capacity: 16,
            policy: RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        })?;
        shard.set_aggregate_capacity(self.cap)?;
        let mut owners = 0;
        for actor in &self.actors {
            if self.owners & actor.bit != 0 {
                let run = actor.reservation.run;
                submit(&shard, run, &actor.workflow)?;
                compare(shard.tick(), Ok(true))?;
                check_submission_trace(&mut shard, Some(run))?;
                owners |= actor.bit;
                self.check(&shard, owners, self.cap)?;
            }
        }
        Ok(shard)
    }

    fn submission(&self, actor: &Actor, allowed: bool) -> TestResult {
        let mut shard = self.fresh()?;
        let run = actor.reservation.run;
        submit(&shard, run, &actor.workflow)?;
        let result = shard.tick();
        if self.owners & actor.bit != 0 {
            compare(allowed, false)?;
            compare(result, Err(RuntimeError::RunAlreadyExists))?;
        } else if allowed {
            compare(result, Ok(true))?;
        } else {
            self.check_refusal(result, self.owners | actor.bit, self.cap)?;
        }
        check_submission_trace(&mut shard, allowed.then_some(run))?;
        let owners = if allowed {
            self.owners | actor.bit
        } else {
            self.owners
        };
        self.check(&shard, owners, self.cap)
    }

    fn replay(&self, submit_mask: u8, release_mask: u8, adjust_mask: u8) -> TestResult {
        compare(submit_mask & !7, 0)?;
        compare(release_mask, self.owners)?;
        for actor in &self.actors {
            self.submission(actor, submit_mask & actor.bit != 0)?;
            // Unknown-run cancellation is outside the model's Release action.
            if release_mask & actor.bit != 0 {
                let mut shard = self.fresh()?;
                cancel(&mut shard, actor.reservation.run)?;
                self.check(&shard, self.owners & !actor.bit, self.cap)?;
            }
        }
        for (bit, runs, cost, units) in LIMITS {
            let mut shard = self.fresh()?;
            let target = limits(runs, cost, units)?;
            let result = shard.set_aggregate_capacity(target);
            if adjust_mask & bit != 0 {
                result?;
                self.check(&shard, self.owners, target)?;
            } else {
                self.check_refusal(result, self.owners, target)?;
                self.check(&shard, self.owners, self.cap)?;
            }
        }
        Ok(())
    }

    fn check_refusal<T: std::fmt::Debug>(
        &self,
        result: Result<T, RuntimeError>,
        owners: u8,
        cap: AggregateResourceCapacity,
    ) -> TestResult {
        let Err(RuntimeError::ResourceQuotaExceeded {
            resource,
            requested,
            available,
        }) = result
        else {
            return Err(format!("expected aggregate refusal, got {result:?}").into());
        };
        let expected = match resource {
            "max_cost_units" => (self.cost(owners)?, cap.max_cost_units),
            "max_active_runs" => (u64::from(owners.count_ones()), cap.max_active_runs),
            "max_steps_executable" => (
                steps(u8::try_from(owners.count_ones())?)?,
                cap.max_steps_executable,
            ),
            _ => return Err(format!("unexpected quota dimension {resource}").into()),
        };
        compare((requested, available), expected)?;
        compare(requested > available, true)
    }
}

#[test]
fn replay_projected_reservation_matrix() -> TestResult {
    visit_rows(Projection::replay)
}

fn actors() -> TestResult<[Actor; 3]> {
    Ok([
        Actor::new(1, 1, 0)?,
        Actor::new(2, 2, 1)?,
        Actor::new(4, 3, 2)?,
    ])
}

fn visit_rows(mut check: impl FnMut(&Projection, u8, u8, u8) -> TestResult) -> TestResult {
    let mut seen = BTreeSet::new();
    for line in MATRIX.lines() {
        let fields = line
            .split_ascii_whitespace()
            .map(str::parse::<u8>)
            .collect::<Result<Vec<_>, _>>()?;
        let [
            owners,
            runs,
            cost,
            units,
            used_cost,
            used_steps,
            submit,
            release,
            adjust,
        ]: [u8; 9] = fields
            .try_into()
            .map_err(|_| format!("invalid projection {line}"))?;
        compare(owners & !7, 0)?;
        compare(
            LIMITS
                .iter()
                .any(|&(_, r, c, s)| (r, c, s) == (runs, cost, units)),
            true,
        )?;
        compare(seen.insert((owners, runs, cost, units)), true)?;
        let projection = Projection {
            actors: actors()?,
            owners,
            cap: limits(runs, cost, units)?,
        };
        let initial = projection.fresh()?;
        projection.check(&initial, owners, projection.cap)?;
        let usage = initial.status().active_usage;
        compare(usage.max_cost_units, u64::from(used_cost))?;
        compare(usage.max_steps_executable, steps(used_steps)?)?;
        check(&projection, submit, release, adjust)
            .map_err(|err| format!("projection {line}: {err}"))?;
    }
    compare(seen.len(), 35)
}
