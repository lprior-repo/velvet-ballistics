//! TLC 1.8.0 TimerAuthority DOT to shortest per-edge replay traces.
//! A state retains the last delivery, so two identical refusals can form
//! a self-loop. Include that edge even though BFS already visited its target.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::{env, fs};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct State {
    op: char,
    presented: u8,
    accepted: bool,
    generation: u8,
    inbox: Vec<u8>,
}

fn sequence(value: &str) -> Result<Vec<u8>> {
    match value {
        "<<>>" => Ok(vec![]),
        "<<1>>" => Ok(vec![1]),
        "<<2>>" => Ok(vec![2]),
        "<<1, 1>>" => Ok(vec![1, 1]),
        "<<1, 2>>" => Ok(vec![1, 2]),
        "<<2, 2>>" => Ok(vec![2, 2]),
        _ => Err(format!("invalid timer sequence {value}").into()),
    }
}

fn parse_state(label: &str) -> Result<State> {
    let mut fields = BTreeMap::new();
    for field in label.split(r"\n") {
        let (name, value) = field
            .strip_prefix(r"/\\ ")
            .and_then(|s| s.split_once(" = "))
            .ok_or("bad field syntax")?;
        if fields.insert(name, value).is_some() {
            return Err(format!("duplicate field {name}").into());
        }
    }
    let mut take = |name: &str| fields.remove(name).ok_or_else(|| format!("missing {name}"));
    let op = match take("op")? {
        r#"\"Init\""# => 'I',
        r#"\"Auto\""# => 'A',
        r#"\"Enqueue\""# => 'E',
        r#"\"Dispatch\""# => 'D',
        _ => return Err("invalid operation".into()),
    };
    let presented = take("presented")?.parse()?;
    let accepted = match take("accepted")? {
        "TRUE" => true,
        "FALSE" => false,
        _ => return Err("invalid acceptance".into()),
    };
    let generation = take("generation")?.parse()?;
    let inbox = sequence(take("inbox")?)?;
    let history = sequence(take("history")?)?;
    if !fields.is_empty()
        || !matches!(
            (history.as_slice(), generation),
            ([], 1) | ([1], 2) | ([1, 2], 0)
        )
    {
        return Err("unexpected fields or inconsistent resolution history".into());
    }
    Ok(State {
        op,
        presented,
        accepted,
        generation,
        inbox,
    })
}

impl State {
    fn token(&self) -> String {
        let sign = if self.accepted { '+' } else { '-' };
        let queue = if self.inbox.is_empty() {
            "-".to_owned()
        } else {
            self.inbox.iter().map(u8::to_string).collect()
        };
        format!(
            "{}{}{sign}{}:{queue}",
            self.op, self.presented, self.generation
        )
    }

    // Independent check on the actual edge set, including refusal targets.
    fn successors(&self) -> BTreeSet<Self> {
        let mut next = BTreeSet::new();
        if self.inbox.len() < 2 {
            let captured = if self.generation == 1 { 1 } else { 2 };
            for presented in 1..=captured {
                let accepted = presented == self.generation;
                let mut inbox = self.inbox.clone();
                if accepted {
                    inbox.push(presented);
                }
                next.insert(Self {
                    op: 'E',
                    presented,
                    accepted,
                    generation: self.generation,
                    inbox,
                });
            }
        }
        let (op, presented, inbox) = match self.inbox.split_first() {
            Some((&first, rest)) => ('D', first, rest.to_vec()),
            None if self.generation != 0 => ('A', self.generation, vec![]),
            None => return next,
        };
        let accepted = presented == self.generation;
        let generation = match (accepted, self.generation) {
            (true, 1) => 2,
            (true, _) => 0,
            (false, old) => old,
        };
        next.insert(Self {
            op,
            presented,
            accepted,
            generation,
            inbox,
        });
        next
    }
}

fn traces(dot: &str) -> Result<BTreeSet<String>> {
    let init = State {
        op: 'I',
        presented: 0,
        accepted: false,
        generation: 1,
        inbox: vec![],
    };
    let mut states = BTreeMap::new();
    let mut edges = Vec::new();
    for line in dot.lines() {
        if matches!(
            line,
            "strict digraph DiskGraph {"
                | "node [shape=box,style=rounded]"
                | "nodesep=0.35;"
                | "subgraph cluster_graph {"
                | "color=\"white\";"
                | "}"
        ) || line.starts_with("{rank = same; ")
        {
            continue;
        }
        let (id, rest) = line.split_once(' ').ok_or("malformed graph record")?;
        let id = id.parse::<i64>()?;
        if let Some(edge) = rest.strip_prefix("-> ") {
            let to = edge
                .strip_suffix(r#" [label="",color="black",fontcolor="black"];"#)
                .ok_or("bad edge")?
                .parse::<i64>()?;
            edges.push((id, to));
            continue;
        }
        let record = rest.strip_prefix("[label=\"").ok_or("bad node")?;
        let (label, style) = record.split_once("\",").ok_or("missing node style")?;
        let state = parse_state(label)?;
        let expected = if state == init {
            "style = filled]".to_owned()
        } else {
            format!("tooltip=\"{label}\"];")
        };
        if style != expected || states.insert(id, state).is_some() {
            return Err("inconsistent node or duplicate ID".into());
        }
    }
    let mut graph: BTreeMap<_, BTreeSet<State>> = states
        .values()
        .cloned()
        .map(|s| (s, BTreeSet::new()))
        .collect();
    if states.len() != 22 || graph.len() != 22 || edges.len() != 53 {
        return Err("expected 22 distinct states and 53 transitions".into());
    }
    for (from, to) in edges {
        let origin = states.get(&from).ok_or("unknown source")?;
        let target = states.get(&to).ok_or("unknown target")?;
        if !graph
            .get_mut(origin)
            .ok_or("missing origin")?
            .insert(target.clone())
        {
            return Err("duplicate transition".into());
        }
    }

    // Use semantic state ordering for shortest path ties. DOT IDs and ordering
    // are implementation details and cannot affect the generated fixture.
    let mut seen = BTreeSet::from([init.clone()]);
    let mut pending = VecDeque::from([(init, String::new())]);
    let mut output = BTreeSet::new();
    while let Some((source, path)) = pending.pop_front() {
        let targets = graph.get(&source).ok_or("missing initial state")?;
        if *targets != source.successors() {
            return Err(format!("incorrect timer successors for {source:?}").into());
        }
        for target in targets {
            let trace = if path.is_empty() {
                target.token()
            } else {
                format!("{path} {}", target.token())
            };
            if seen.insert(target.clone()) {
                pending.push_back((target.clone(), trace.clone()));
            }
            output.insert(trace);
        }
    }
    if seen.len() != 22 || output.len() != 53 {
        return Err("incomplete graph traversal".into());
    }
    Ok(output)
}

fn main() -> Result<()> {
    let graph = env::args_os()
        .nth(1)
        .ok_or("expected TimerAuthority graph.dot")?;
    for trace in traces(&fs::read_to_string(graph)?)? {
        println!("{trace}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Result<String> {
        Ok(fs::read_to_string(
            env::var_os("TIMER_DOT").ok_or("missing TIMER_DOT")?,
        )?)
    }

    #[test]
    fn redirected_and_missing_edges_are_rejected() -> Result<()> {
        let dot = fixture()?;
        let edge = dot
            .lines()
            .find(|line| line.contains(" -> "))
            .ok_or("missing edge")?;
        let (from, target) = edge.split_once(" -> ").ok_or("bad edge")?;
        let (to, _) = target.split_once(' ').ok_or("bad edge target")?;
        let redirected = edge.replacen(&format!("-> {to} "), &format!("-> {from} "), 1);
        for invalid in [
            dot.replacen(edge, &redirected, 1),
            dot.replacen(&format!("{edge}\n"), "", 1),
        ] {
            if traces(&invalid).is_ok() {
                return Err("invalid graph passed".into());
            }
        }
        Ok(())
    }

    #[test]
    fn renamed_ids_and_reordered_edges_keep_the_same_traces() -> Result<()> {
        let dot = fixture()?;
        let initial = dot
            .lines()
            .find(|line| line.ends_with("style = filled]"))
            .and_then(|line| line.split_whitespace().next())
            .ok_or("missing init")?;
        let changed = dot.replace(initial, "0");
        let reordered = changed.lines().rev().collect::<Vec<_>>().join("\n");
        if traces(&reordered)? != traces(&dot)? {
            return Err("unstable timer traces".into());
        }
        Ok(())
    }

    #[test]
    fn malformed_state_is_rejected() -> Result<()> {
        let dot = fixture()?;
        for replacement in [
            "history = <<2>>",
            "history = <<1>>",
            "extra = <<>>",
            r"history = <<>>\n/\\ extra = 0",
            r#"history = <<>>\n/\\ op = \"Init\""#,
        ] {
            if traces(&dot.replace("history = <<>>", replacement)).is_ok() {
                return Err(format!("accepted {replacement}").into());
            }
        }
        Ok(())
    }
}
