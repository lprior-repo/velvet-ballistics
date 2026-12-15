//! TLC 1.8.0 TimerAuthority DOT to shortest per-edge replay traces.
//! A state retains the last delivery, so two identical refusals can form
//! a self-loop. Include that edge even though BFS already visited its target.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::{env, fs};
#[path = "timer-graph.rs"]
mod graph;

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
    graph::traces(
        dot,
        init,
        (22, 53),
        parse_state,
        State::successors,
        State::token,
    )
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
