use super::{Graph, LIMITS, RUNS, Result, State, Vertex, WIDE};
use std::collections::{BTreeMap, BTreeSet};

// Accept exactly the eight fields in TLC's escaped DOT format, in any order.
fn parse_node(label: &str) -> Result<(State<'_>, [u8; 3])> {
    let mut fields = BTreeMap::new();
    for line in label.split(r"\n") {
        let (key, value) = line
            .strip_prefix(r"/\\ ")
            .and_then(|s| s.split_once(" = "))
            .ok_or("invalid TLC field")?;
        if fields.insert(key, value).is_some() {
            return Err("duplicate field".into());
        }
    }
    if fields.len() != 8 {
        return Err("unexpected TLC state fields".into());
    }
    let field = |name| fields.get(name).copied().ok_or("missing TLC field");
    let phases = field("phase")?
        .strip_prefix(r#"<<\""#)
        .and_then(|s| s.strip_suffix(r#"\">>"#))
        .ok_or("invalid phase tuple")?;
    let phase: [&str; 3] = phases
        .split(r#"\", \""#)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "expected three phases")?;
    let cap = field("capacity")?;
    let capacity = LIMITS
        .into_iter()
        .find(|[r, c, s]| cap == format!("[runs |-> {r}, maxCost |-> {c}, maxSteps |-> {s}]"))
        .ok_or("invalid capacity")?;
    let refused = match field("refused")? {
        "TRUE" => true,
        "FALSE" => false,
        _ => return Err("invalid refusal".into()),
    };
    let mut owners = Vec::new();
    let mut durable = Vec::new();
    let mut mask = 0;
    for (p, (run_id, bit)) in phase.into_iter().zip(RUNS) {
        let run = run_id.to_string();
        if matches!(p, "active" | "staged") {
            owners.push(run.clone());
            mask |= bit;
        }
        match p {
            "active" | "recoverable" => durable.push(run),
            "new" | "released" | "staged" | "failed" => (),
            _ => return Err("invalid phase".into()),
        }
    }
    if field("owners")? != format!("{{{}}}", owners.join(", "))
        || field("durable")? != format!("{{{}}}", durable.join(", "))
        || field("count")?.parse::<usize>()? != owners.len()
    {
        return Err("wrong owners, durable set or count".into());
    }
    Ok((
        State {
            phase,
            capacity,
            refused,
        },
        [mask, field("cost")?.parse()?, field("steps")?.parse()?],
    ))
}

pub(super) fn parse_graph(dot: &str) -> Result<Graph<'_>> {
    let mut nodes = BTreeMap::new();
    let mut graph = Graph::new();
    let mut edges = Vec::new();
    let mut roots = Vec::new();
    for line in dot.lines() {
        if !line
            .trim_start_matches('-')
            .starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let (ids, attrs) = line
            .strip_suffix(';')
            .unwrap_or(line)
            .strip_suffix(']')
            .and_then(|s| s.split_once(" ["))
            .ok_or("malformed node or edge")?;
        if let Some((from, to)) = ids.split_once(" -> ") {
            if !line.ends_with("];") {
                return Err("malformed edge".into());
            }
            edges.push((from.parse::<i64>()?, to.parse::<i64>()?));
            continue;
        }
        let label = attrs.strip_prefix("label=\"").ok_or("missing label")?;
        let (label, root) = match label.strip_suffix("\",style = filled") {
            Some(text) => (text, true),
            None => (
                label
                    .split_once("\",tooltip=\"")
                    .ok_or("missing tooltip")?
                    .0,
                false,
            ),
        };
        let (state, usage) = parse_node(label)?;
        let id = ids.parse::<i64>()?;
        if nodes.insert(id, state).is_some()
            || graph
                .insert(
                    state,
                    Vertex {
                        id,
                        usage,
                        next: BTreeSet::new(),
                    },
                )
                .is_some()
        {
            return Err("ambiguous vertex".into());
        }
        if root {
            roots.push(state);
        }
    }
    let initial = State {
        phase: ["new"; 3],
        capacity: WIDE,
        refused: false,
    };
    if roots != [initial] || nodes.len() != 1829 || edges.len() != 18674 {
        return Err("unexpected root or incomplete graph".into());
    }
    for (from, to) in edges {
        let source = nodes.get(&from).ok_or("missing source")?;
        let target = nodes.get(&to).ok_or("missing target")?;
        graph
            .get_mut(source)
            .ok_or("invalid source")?
            .next
            .insert(*target);
    }
    Ok(graph)
}

// Check multiplicity in the original DOT stream, before deduplicating edges.
pub(super) fn redirect(dot: &str, from: i64, one: i64, two: i64) -> Result<String> {
    let before = format!("\n{from} -> {one} [");
    let after = format!("\n{from} -> {two} [");
    if dot.matches(&before).count() != 1 || dot.contains(&after) {
        return Err("expected one distinct Recover(1) edge to redirect".into());
    }
    Ok(dot.replacen(&before, &after, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABEL: &str = concat!(
        r"/\\ capacity = [runs |-> 3, maxCost |-> 6, maxSteps |-> 6]",
        r"\n/\\ cost = 3\n/\\ refused = FALSE\n/\\ owners = {1, 2}\n/\\ steps = 2",
        r#"\n/\\ phase = <<\"active\", \"staged\", \"recoverable\">>"#,
        r"\n/\\ durable = {1, 3}\n/\\ count = 2",
    );

    #[test]
    fn validates_live_and_durable_sets_independently() -> Result<()> {
        let (state, usage) = parse_node(LABEL)?;
        assert_eq!(state.phase, ["active", "staged", "recoverable"]);
        assert_eq!(usage, [3, 3, 2]);
        for (original, invalid) in [
            ("{1, 2}", "{1, 3}"),
            ("{1, 3}", "{1, 2}"),
            ("count = 2", "count = 1"),
            ("FALSE", "false"),
            ("maxSteps |-> 6", "maxSteps |-> 5"),
            ("count", "steps"),
            ("recoverable", "other"),
        ] {
            assert!(
                parse_node(&LABEL.replace(original, invalid)).is_err(),
                "{invalid}"
            );
        }
        Ok(())
    }

    #[test]
    fn redirect_requires_one_edge_and_a_new_destination() -> Result<()> {
        let edge = "\n-10 -> 21 [];";
        assert_eq!(redirect(edge, -10, 21, 22)?, "\n-10 -> 22 [];");
        assert!(redirect(&edge.repeat(2), -10, 21, 22).is_err());
        assert!(redirect(&format!("{edge}\n-10 -> 22 [];"), -10, 21, 22).is_err());
        assert!(redirect(edge, 10, 21, 22).is_err());
        Ok(())
    }
}
