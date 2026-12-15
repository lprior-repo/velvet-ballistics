//! Independent seed ranges for the runtime and strict workflow harnesses.
//! Offsets never wrap. Only the mapping from an offset to a u64 seed wraps.

const MAX_WORKERS: u64 = 65_536;
const RUNTIME_LIMIT: u64 = 1_000_000;
const WORKFLOW_LIMIT: u64 = 4_096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub workers: u64,
    pub runtime: Stream,
    pub workflow: Stream,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    pub base: u64,
    pub count: u64,
    pub shards: Vec<Shard>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shard {
    pub worker: u64,
    pub offset: u64,
    pub seed: u64,
    pub count: u64,
}

fn check_bounds(workers: u64, count: u64, limit: u64) -> Result<(), String> {
    if !(1..=MAX_WORKERS).contains(&workers) {
        return Err(format!("worker count {workers} outside 1..={MAX_WORKERS}"));
    }
    if count.div_ceil(workers) > limit {
        return Err(format!(
            "{count} cases exceed the per-worker limit of {limit} with {workers} workers"
        ));
    }
    Ok(())
}

fn partition(workers: u64, base: u64, count: u64, limit: u64) -> Result<Stream, String> {
    check_bounds(workers, count, limit)?;
    let mut shards = Vec::new();
    let mut offset = 0;
    for worker in 0..workers.min(count) {
        // Round up the remaining share so lower worker IDs get the extra cases.
        let remaining = count.checked_sub(offset).ok_or("offset exceeds count")?;
        let slots = workers.checked_sub(worker).ok_or("worker exceeds limit")?;
        let size = remaining.div_ceil(slots);
        shards.push(Shard {
            worker,
            offset,
            seed: base.wrapping_add(offset),
            count: size,
        });
        offset = offset.checked_add(size).ok_or("offset overflow")?;
    }
    Ok(Stream {
        base,
        count,
        shards,
    })
}

/// Assign at most one nonempty shard to each worker in each stream.
pub fn make_plan(
    workers: u64,
    runtime_seed: u64,
    runtime_cases: u64,
    workflow_seed: u64,
    workflow_cases: u64,
) -> Result<Plan, String> {
    let plan = Plan {
        workers,
        runtime: partition(workers, runtime_seed, runtime_cases, RUNTIME_LIMIT)?,
        workflow: partition(workers, workflow_seed, workflow_cases, WORKFLOW_LIMIT)?,
    };
    validate(&plan)?;
    Ok(plan)
}

fn check_stream(workers: u64, stream: &Stream, limit: u64) -> Result<(), String> {
    check_bounds(workers, stream.count, limit)?;
    let expected = workers.min(stream.count);
    if u64::try_from(stream.shards.len()).ok() != Some(expected) {
        return Err(format!("expected {expected} nonempty shards"));
    }
    let size = stream.count.checked_div(workers).ok_or("zero workers")?;
    let extra = stream.count.checked_rem(workers).ok_or("zero workers")?;
    let mut cursor = 0_u64;
    for (worker, shard) in (0..expected).zip(&stream.shards) {
        if shard.worker != worker || shard.offset != cursor {
            return Err(format!("wrong worker or offset at shard {worker}"));
        }
        if shard.seed != stream.base.wrapping_add(cursor) {
            return Err(format!("wrong starting seed at shard {worker}"));
        }
        let count = size
            .checked_add(u64::from(worker < extra))
            .ok_or("count overflow")?;
        if shard.count != count || !(1..=limit).contains(&shard.count) {
            return Err(format!("expected {count} cases at shard {worker}"));
        }
        cursor = cursor.checked_add(shard.count).ok_or("offset overflow")?;
    }
    if cursor != stream.count {
        return Err("coverage differs from the requested total".into());
    }
    Ok(())
}

/// Verify coverage in linear time in the number of workers, independently of case count.
pub fn validate(plan: &Plan) -> Result<(), String> {
    check_stream(plan.workers, &plan.runtime, RUNTIME_LIMIT)
        .map_err(|error| format!("runtime stream {error}"))?;
    check_stream(plan.workers, &plan.workflow, WORKFLOW_LIMIT)
        .map_err(|error| format!("workflow stream {error}"))
}

impl Stream {
    // Only numeric values and internal, fixed keys enter this JSON encoding.
    fn json(&self, key: &str) -> String {
        let mut out = format!(
            r#"{{"base":"{}","count":"{}","shards":["#,
            self.base, self.count
        );
        for (i, shard) in self.shards.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            out.push_str(&format!(
                r#"{{"worker":{},"offset":"{}","env":{{"VB_DST_SEED":"{}","{key}":"{}"}}}}"#,
                shard.worker, shard.offset, shard.seed, shard.count,
            ));
        }
        out.push_str("]}");
        out
    }
}

impl Plan {
    /// Serialize a validated manifest with lossless decimal seed, offset and count strings.
    pub fn to_json(&self) -> Result<String, String> {
        validate(self)?;
        let runtime = self.runtime.json("VB_DST_CASES");
        let workflow = self.workflow.json("VB_DST_WORKFLOW_CASES");
        Ok(format!(
            r#"{{"schema":"vb-seeds-v1","workers":{},"streams":{{"runtime":{runtime},"workflow":{workflow}}}}}"#,
            self.workers,
        ))
    }
}

#[cfg(test)]
mod tests;
