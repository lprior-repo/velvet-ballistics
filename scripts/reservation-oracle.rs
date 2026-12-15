//! Project TLC admission edges into the shard DST fixture. Each row contains
//! owners, capacity, usage, and masks for submit, release and adjust. Run one
//! uses the low bit. Adjust bits follow lexicographic capacity order.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

#[path = "reservation-graph.rs"]
mod graph;
use graph::parse_graph;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Capacity = [u8; 3];
type Rows = BTreeMap<(u8, Capacity), [u8; 5]>;
type Graph<'a> = BTreeMap<State<'a>, Vertex<'a>>;

const WIDE: Capacity = [3, 6, 6];
const LIMITS: [Capacity; 8] = [
    [1, 2, 2],
    [1, 2, 6],
    [1, 6, 2],
    [1, 6, 6],
    [3, 2, 2],
    [3, 2, 6],
    [3, 6, 2],
    WIDE,
];
const MAX_BYTES: u64 = 4 * 1024 * 1024;
// Run ID doubles as the cost of that run. The other number is its mask bit.
const RUNS: [(u8, u8); 3] = [(1, 1), (2, 2), (3, 4)];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct State<'a> {
    phase: [&'a str; 3],
    capacity: Capacity,
    refused: bool,
}

impl<'a> State<'a> {
    fn change(mut self, index: usize, phase: &'a str) -> Result<Self> {
        *self.phase.get_mut(index).ok_or("invalid run index")? = phase;
        self.refused = false;
        Ok(self)
    }
}

struct Vertex<'a> {
    id: i64,
    usage: [u8; 3],
    next: BTreeSet<State<'a>>,
}

fn project(graph: &Graph<'_>) -> Result<Rows> {
    let mut rows = Rows::new();
    for (&state, vertex) in graph {
        if !state
            .phase
            .iter()
            .all(|p| matches!(*p, "active" | "new" | "released"))
        {
            continue;
        }
        let [owners, cost, steps] = vertex.usage;
        let next = &vertex.next;
        let (mut submit, mut release, mut adjust) = (0, 0, 0);
        for (i, (phase, (_, bit))) in state.phase.into_iter().zip(RUNS).enumerate() {
            let staged = state.change(i, "staged")?;
            if phase == "active" {
                if !next.contains(&state.change(i, "released")?) {
                    return Err("missing release".into());
                }
                release |= bit;
            } else if next.contains(&staged) {
                if !graph
                    .get(&staged)
                    .ok_or("missing staged state")?
                    .next
                    .contains(&state.change(i, "active")?)
                {
                    return Err("missing persist".into());
                }
                submit |= bit;
            }
        }
        for (i, capacity) in LIMITS.into_iter().enumerate() {
            if next.contains(&State {
                capacity,
                refused: false,
                ..state
            }) {
                adjust |= 1 << i;
            }
        }
        if (submit != 7 || adjust != 255)
            != next.contains(&State {
                refused: true,
                ..state
            })
        {
            return Err("refusal mismatch".into());
        }
        // Prior refusal and release cannot alter eligibility at the same usage.
        let values = [cost, steps, submit, release, adjust];
        if rows
            .insert((owners, state.capacity), values)
            .is_some_and(|prev| prev != values)
        {
            return Err("history-dependent outcomes".into());
        }
    }
    if rows.len() != 35 {
        return Err("unexpected ledger projection size".into());
    }
    check_recovery(graph, &rows)?;
    Ok(rows)
}

fn check_recovery(graph: &Graph<'_>, rows: &Rows) -> Result<()> {
    let mut full = BTreeSet::new();
    let (mut accepted, mut rejected, mut restarts) = (0usize, 0usize, 0usize);
    for (&state, vertex) in graph {
        let phase = state.phase;
        if !phase
            .iter()
            .all(|p| matches!(*p, "active" | "recoverable" | "new"))
        {
            continue;
        }
        let [owners, cost, steps] = vertex.usage;
        let key = (owners, state.capacity);
        let &[expected_cost, expected_steps, submit, _, _] =
            rows.get(&key).ok_or("unprojected usage")?;
        if (cost, steps) != (expected_cost, expected_steps) {
            return Err("recovery usage mismatch".into());
        }
        if !state.refused && !phase.contains(&"new") {
            full.insert(key);
        }
        let next = &vertex.next;
        let count = usize::from(!state.refused);
        if phase.contains(&"active") && phase.contains(&"recoverable") {
            let reset = phase.map(|p| if p == "active" { "recoverable" } else { p });
            let restart = State {
                phase: reset,
                refused: false,
                ..state
            };
            if !next.contains(&restart)
                || graph.get(&restart).ok_or("missing restart")?.usage != [0; 3]
            {
                return Err("invalid partial recovery restart".into());
            }
            restarts = restarts.checked_add(count).ok_or("count overflow")?;
        }
        for (i, (p, (run, bit))) in phase.into_iter().zip(RUNS).enumerate() {
            if p != "recoverable" {
                continue;
            }
            let recovered = state.change(i, "active")?;
            let allowed = submit & bit != 0;
            if next.contains(&recovered) != allowed {
                return Err(format!("recovery mismatch for run {run} in {state:?}").into());
            }
            if allowed {
                let expected = [
                    owners | bit,
                    cost.checked_add(run).ok_or("cost overflow")?,
                    steps.checked_add(1).ok_or("steps overflow")?,
                ];
                if graph
                    .get(&recovered)
                    .ok_or("missing recovered state")?
                    .usage
                    != expected
                {
                    return Err("wrong recovered charge".into());
                }
                accepted = accepted.checked_add(count).ok_or("count overflow")?;
            } else {
                let refusal = State {
                    refused: true,
                    ..state
                };
                if !next.contains(&refusal)
                    || graph.get(&refusal).ok_or("missing refusal state")?.usage != vertex.usage
                {
                    return Err("missing unchanged refusal".into());
                }
                rejected = rejected.checked_add(count).ok_or("count overflow")?;
            }
        }
    }
    if !full.into_iter().eq(rows.keys().copied()) || (accepted, rejected, restarts) != (107, 75, 66)
    {
        return Err("incomplete recovery projection".into());
    }
    Ok(())
}

// Redirect exactly one recovery to an impossible two-run recovery. The rest
// of the graph, including its cardinality, stays unchanged.
fn check_missing_recovery(graph: &Graph<'_>, dot: &str) -> Result<()> {
    let start = State {
        phase: ["recoverable"; 3],
        capacity: WIDE,
        refused: false,
    };
    let one = start.change(0, "active")?;
    let two = one.change(1, "active")?;
    let id = |state| {
        graph
            .get(&state)
            .map(|v| v.id)
            .ok_or("missing recovery mutation state")
    };
    let mutant = graph::redirect(dot, id(start)?, id(one)?, id(two)?)?;
    match project(&parse_graph(&mutant)?) {
        Err(error) if error.to_string() == format!("recovery mismatch for run 1 in {start:?}") => {
            eprintln!("missing-recovery caught by recovery projection");
            Ok(())
        }
        Err(error) => Err(error),
        Ok(_) => Err("oracle accepted a missing Recover(1) edge".into()),
    }
}

fn prepare_mutants(root: &Path) -> Result<()> {
    let model = fs::read_to_string(root.join("baseline/ShardReservations.tla"))?;
    for (name, before, after) in [
        ("wrong-debit", "cost' = cost - Cost[r]", "cost' = cost - 1"),
        (
            "missing-release",
            r"owners' = owners \ {r}",
            r#"owners' = IF destination = "released" THEN owners ELSE owners \ {r}"#,
        ),
        (
            "lost-admission",
            r#"THEN "recoverable" ELSE"#,
            r#"THEN "new" ELSE"#,
        ),
        ("missing-count", "count' = count + 1", "count' = count"),
        ("overcommit", r"/\ FitsRun(r)", r"/\ TRUE"),
        (
            "reset-on-restart",
            r"steps' = 0
    /\ UNCHANGED <<capacity, durable>>",
            r"steps' = 0
    /\ capacity' = Wide
    /\ UNCHANGED durable",
        ),
        (
            "reset-on-refusal",
            r"/\ UNCHANGED ledger",
            r"/\ capacity' = Wide /\ UNCHANGED <<phase, owners, durable, count, cost, steps>>",
        ),
    ] {
        if model.matches(before).count() != 1 {
            return Err(format!("expected exactly one mutation site for {name}").into());
        }
        let dir = root.join(name);
        fs::create_dir(&dir)?;
        fs::write(
            dir.join("ShardReservations.tla"),
            model.replacen(before, after, 1),
        )?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let graph_path = args.next().ok_or("expected graph.dot")?;
    let mut data = String::new();
    File::open(graph_path)?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut data)?;
    if data.len() > usize::try_from(MAX_BYTES)? {
        return Err("oversized graph".into());
    }
    let graph = parse_graph(&data)?;
    let rows = project(&graph)?;
    if let Some(root) = args.next() {
        check_missing_recovery(&graph, &data)?;
        prepare_mutants(Path::new(&root))?;
    }
    for ((mask, [runs, c, s]), [cost, steps, submit, release, adjust]) in rows {
        println!("{mask} {runs} {c} {s} {cost} {steps} {submit} {release} {adjust}");
    }
    Ok(())
}
