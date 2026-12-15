//! Extract single and double crash prefix lengths from TLC's QueueCrash DOT dump.
//! This reader accepts only the bounded model's DOT dialect.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::Read;
use std::process::ExitCode;

const MAX_BYTES: u64 = 128 * 1024;
type Result<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    Pending,
    Committed,
    Done,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    crashes: u8,
    phase: Phase,
    cursor: u8,
    length: u8,
}

const INITIAL: State = State {
    crashes: 0,
    phase: Phase::Pending,
    cursor: 1,
    length: 0,
};

type Graph = BTreeMap<State, BTreeMap<Phase, State>>;

fn parse_state(label: &str) -> Result<State> {
    let mut fields = BTreeMap::new();
    for line in label.split(r"\n") {
        let (key, value) = line
            .strip_prefix(r"/\\ ")
            .and_then(|s| s.split_once(" = "))
            .ok_or_else(|| format!("invalid state expression {line}"))?;
        if fields.insert(key, value).is_some() {
            return Err(format!("duplicate field {key}"));
        }
    }
    if fields.len() != 4 {
        return Err("unexpected state fields".into());
    }
    let field = |key: &str| {
        fields
            .get(key)
            .copied()
            .ok_or_else(|| format!("missing field {key}"))
    };
    let phase = match field("phase")? {
        r#"\"Pending\""# => Phase::Pending,
        r#"\"Committed\""# => Phase::Committed,
        r#"\"Down\""# => Phase::Down,
        r#"\"Done\""# => Phase::Done,
        other => return Err(format!("unexpected phase {other}")),
    };
    let length = match field("committed")? {
        "<<>>" => 0,
        "<<1>>" => 1,
        "<<1, 2, 3>>" => 3,
        "<<1, 2, 3, 4>>" => 4,
        other => return Err(format!("invalid atomic prefix {other}")),
    };
    let crashes = field("crashes")?
        .parse::<u8>()
        .map_err(|_| "invalid crashes")?;
    let cursor = field("cursor")?
        .parse::<u8>()
        .map_err(|_| "invalid cursor")?;
    if crashes > 2 || !(1..=4).contains(&cursor) {
        return Err(format!("out of bounds crashes={crashes} cursor={cursor}"));
    }
    Ok(State {
        crashes,
        phase,
        cursor,
        length,
    })
}

fn parse_graph(data: &str) -> Result<Graph> {
    let mut nodes = BTreeMap::new();
    let mut edges = Vec::new();
    let mut roots = Vec::new();
    let mut graph = Graph::new();
    for line in data.lines() {
        if !line
            .trim_start()
            .trim_start_matches('-')
            .starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let (id, body) = line.split_once(' ').ok_or("missing DOT attributes")?;
        let id = id.parse::<i64>().map_err(|_| "invalid node ID")?;
        if let Some(edge) = body.strip_prefix("-> ") {
            let (target, _) = edge
                .strip_suffix("];")
                .and_then(|s| s.split_once(" ["))
                .ok_or("malformed edge")?;
            edges.push((
                id,
                target.parse::<i64>().map_err(|_| "invalid edge target")?,
            ));
            continue;
        }
        let (label, attrs) = body
            .strip_suffix(';')
            .unwrap_or(body)
            .strip_suffix(']')
            .and_then(|s| s.strip_prefix("[label=\""))
            .and_then(|s| s.split_once("\","))
            .ok_or("malformed node")?;
        let state = parse_state(label)?;
        if nodes.insert(id, state).is_some() || graph.insert(state, BTreeMap::new()).is_some() {
            return Err(format!("duplicate node {id} or state {state:?}"));
        }
        if attrs == "style = filled" {
            roots.push(state);
        }
    }
    if roots != [INITIAL] || graph.len() != 47 || edges.len() != 70 {
        return Err(format!(
            "unexpected graph with {} roots, {} nodes and {} edges",
            roots.len(),
            graph.len(),
            edges.len()
        ));
    }
    for (source, target) in edges {
        let before = nodes
            .get(&source)
            .ok_or_else(|| format!("unknown source {source}"))?;
        let after = nodes
            .get(&target)
            .ok_or_else(|| format!("unknown target {target}"))?;
        if after.length < before.length {
            return Err("committed prefix shrank".into());
        }
        let next = graph.get_mut(before).ok_or("unknown state")?;
        if next.insert(after.phase, *after).is_some() {
            return Err(format!(
                "ambiguous {:?} successor of {before:?}",
                after.phase
            ));
        }
    }
    for (state, next) in &graph {
        let progress = match state.phase {
            Phase::Pending => Phase::Committed,
            Phase::Committed if state.cursor == 3 => Phase::Done,
            Phase::Committed | Phase::Down => Phase::Pending,
            Phase::Done => Phase::Done,
        };
        let crash = state.phase != Phase::Down && state.crashes < 2;
        if !next.contains_key(&progress)
            || next.contains_key(&Phase::Down) != crash
            || next.len() != 1 + usize::from(crash)
        {
            return Err(format!("unexpected successor phases for {state:?}"));
        }
    }
    Ok(graph)
}

fn recoveries(graph: &Graph, start: State) -> Result<Vec<State>> {
    let follow = |state: State, phase: Phase| {
        graph
            .get(&state)
            .and_then(|edges| edges.get(&phase))
            .copied()
            .ok_or_else(|| format!("missing {phase:?} successor of {state:?}"))
    };
    let mut recovered = Vec::with_capacity(9);
    let mut state = start;
    for cursor in 1..=3 {
        let committed = follow(state, Phase::Committed)?;
        let retired = follow(
            committed,
            if cursor == 3 {
                Phase::Done
            } else {
                Phase::Pending
            },
        )?;
        if committed.cursor != cursor || retired.cursor != cursor + 1 {
            return Err("invalid cursor transition".into());
        }
        if committed.crashes != start.crashes || retired.crashes != start.crashes {
            return Err("crash count changed during normal progress".into());
        }
        if committed.length != retired.length {
            return Err("retirement changed the prefix".into());
        }
        // Adjacent Rust retirement and pre-commit cuts can project to the same
        // Pending state. Keep both positions in the generated matrix.
        for cut in [state, committed, retired] {
            let down = follow(cut, Phase::Down)?;
            let restart = follow(down, Phase::Pending)?;
            let expected = State {
                crashes: start.crashes + 1,
                phase: Phase::Down,
                cursor: 1,
                length: cut.length,
            };
            let pending = State {
                phase: Phase::Pending,
                ..down
            };
            if down != expected || restart != pending {
                return Err(format!("invalid crash or restart from {cut:?}"));
            }
            recovered.push(restart);
        }
        state = retired;
    }
    Ok(recovered)
}

fn matrix(input: impl Read) -> Result<String> {
    let mut data = String::new();
    let bytes = input
        .take(MAX_BYTES + 1)
        .read_to_string(&mut data)
        .map_err(|e| e.to_string())?;
    if u64::try_from(bytes).map_err(|_| "invalid byte count")? > MAX_BYTES {
        return Err("oversized DOT dump".into());
    }
    let graph = parse_graph(&data)?;
    let mut output = String::new();
    for first in recoveries(&graph, INITIAL)? {
        output.push(char::from(b'0' + first.length));
        for second in recoveries(&graph, first)? {
            output.push(char::from(b'0' + second.length));
        }
        output.push('\n');
    }
    Ok(output)
}

#[test]
fn reject_malformed_tlc_graphs() -> Result<()> {
    let oversized = std::io::repeat(b' ').take(MAX_BYTES + 1);
    assert_eq!(matrix(oversized), Err("oversized DOT dump".into()));
    let path = std::env::var_os("QUEUE_CRASH_DOT").ok_or("missing TLC test graph")?;
    let graph = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    matrix(graph.as_bytes())?;
    let mut edges = graph.lines().filter(|line| line.contains(" -> "));
    let first = edges.next().ok_or("missing first edge")?;
    let second = edges.next().ok_or("missing second edge")?;
    for (bad, reason) in [
        (graph.replacen(second, first, 1), "ambiguous"),
        (graph.replacen(first, "", 1), "unexpected graph"),
        (
            graph.replace("style = filled", "style = rounded"),
            "unexpected graph",
        ),
        (
            graph.replacen("<<1, 2, 3>>", "<<1, 2>>", 1),
            "invalid atomic prefix",
        ),
    ] {
        let result = matrix(bad.as_bytes());
        if !matches!(&result, Err(error) if error.starts_with(reason)) {
            return Err(format!("expected {reason}, got {result:?}"));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(path), None) = (args.next(), args.next()) else {
        eprintln!("usage: queue-crash-oracle graph.dot");
        return ExitCode::FAILURE;
    };
    match std::fs::File::open(path)
        .map_err(|e| e.to_string())
        .and_then(matrix)
    {
        Ok(rows) => {
            print!("{rows}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("invalid QueueCrash graph: {error}");
            ExitCode::FAILURE
        }
    }
}
