//! StrictTimerRecovery DOT to deterministic per-edge Rust replay inputs.
#![forbid(unsafe_code)]
#[path = "timer-graph.rs"]
mod graph;

use std::collections::{BTreeMap, BTreeSet};
use std::{env, fs};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const ROWS: [&str; 18] = [
    "Accepted",
    "Admission",
    "Compatibility",
    "BudgetOrigin",
    "Start0",
    "Slot0",
    "Success0",
    "Start1",
    "Deadline1",
    "Schedule1",
    "Resolved1",
    "Start2",
    "Deadline2",
    "Schedule2",
    "Resolved2",
    "Start3",
    "Success3",
    "Finished",
];

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct State {
    label: String,
    restarts: u8,
    refused: bool,
}

impl State {
    fn token(&self) -> String {
        self.label.clone()
    }

    fn successors(&self) -> BTreeSet<Self> {
        let mut targets = BTreeSet::new();
        let mut add = |label: &str| {
            let restart = label.starts_with('R');
            let fault = label.starts_with('X');
            if (restart || fault) && self.restarts >= 2 || fault && self.refused {
                return;
            }
            targets.insert(State {
                label: label.to_owned(),
                restarts: self.restarts + u8::from(restart),
                refused: self.refused || fault,
            });
        };
        match self.label.as_str() {
            "Init" | "R1" => {
                add("F2");
                add("R1");
                add("XG");
            }
            "XG" => add("R2"),
            "F2" | "R2" | "S2" => {
                add("F0");
                add("R2");
                add("S2");
                add("XH");
            }
            "XH" => add("R0"),
            "F0" | "R0" | "S0" => {
                add("R0");
                add("S0");
            }
            _ => {}
        }
        targets
    }
}

fn parse_state(text: &str) -> Result<State> {
    // TLC wraps long journal values onto continuation lines.
    let mut fields = BTreeMap::new();
    for field in text
        .strip_prefix(r"/\\ ")
        .ok_or("bad node prefix")?
        .split(r"\n/\\ ")
    {
        let (key, value) = field.split_once(" = ").ok_or("bad field")?;
        if fields.insert(key, value).is_some() {
            return Err("duplicate state field".into());
        }
    }
    let mut take = |key: &str| fields.remove(key).ok_or_else(|| format!("missing {key}"));
    let label = take("label")?
        .strip_prefix("\\\"")
        .and_then(|s| s.strip_suffix("\\\""))
        .ok_or("bad label")?;
    let (length, pc, charged, token) = match label {
        "Init" | "R1" => (10, 1, 2, 10),
        "XG" => (11, 2, 2, 0),
        "R2" | "F2" | "S2" => (14, 2, 3, 14),
        "XH" => (15, 3, 3, 0),
        "R0" | "F0" | "S0" => (18, 3, 4, 0),
        _ => return Err("unknown transition".into()),
    };
    let done = if length == 18 { "TRUE" } else { "FALSE" };
    let live = format!("[pc |-> {pc}, charged |-> {charged}, token |-> {token}, done |-> {done}]");
    if take("live")? != live
        || take("paused")?
            != if label.starts_with('X') {
                "TRUE"
            } else {
                "FALSE"
            }
    {
        return Err("invalid live timer state".into());
    }
    let journal = take("journal")?.replace(r"\n", " ");
    let mut rows = journal
        .strip_prefix("<<")
        .and_then(|s| s.strip_suffix(">>"))
        .ok_or("bad journal")?
        .split(',');
    for expected in ROWS.iter().take(length) {
        let row = rows.next().ok_or("missing journal row")?;
        if row.trim() != format!("\\\"{expected}\\\"") {
            return Err(format!("unexpected journal row {row}").into());
        }
    }
    let restarts = take("restarts")?.parse()?;
    let refused = match take("refused")? {
        "FALSE" => false,
        "TRUE" => true,
        _ => return Err("invalid refusal marker".into()),
    };
    if rows.next().is_some() || !fields.is_empty() || restarts > 2 {
        return Err("unexpected journal, state fields or restart count".into());
    }
    Ok(State {
        label: label.into(),
        restarts,
        refused,
    })
}

fn traces(dot: &str) -> Result<BTreeSet<String>> {
    let initial = State {
        label: "Init".into(),
        restarts: 0,
        refused: false,
    };
    graph::traces(
        dot,
        initial,
        (33, 69),
        parse_state,
        State::successors,
        State::token,
    )
}

fn main() -> Result<()> {
    let dot = env::args_os()
        .nth(1)
        .ok_or("expected StrictTimerRecovery graph.dot")?;
    for trace in traces(&fs::read_to_string(dot)?)? {
        println!("{trace}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn baseline() -> Result<BTreeSet<String>> {
        let path = env::var_os("STRICT_TIMER_DOT").ok_or("missing STRICT_TIMER_DOT")?;
        traces(&fs::read_to_string(path)?)
    }

    #[test]
    fn covers_every_baseline_edge() -> Result<()> {
        let traces = baseline()?;
        assert_eq!(traces.len(), 69);
        let steps: usize = traces
            .iter()
            .map(|line| line.split_whitespace().count())
            .sum();
        assert_eq!(steps, 247);
        let mut counts = BTreeMap::new();
        for line in &traces {
            let last = line.split_whitespace().next_back().ok_or("empty trace")?;
            *counts.entry(last).or_insert(0) += 1;
        }
        assert_eq!(
            counts,
            BTreeMap::from([
                ("R1", 2),
                ("XG", 2),
                ("F2", 3),
                ("R2", 9),
                ("S2", 12),
                ("XH", 5),
                ("F0", 12),
                ("R0", 10),
                ("S0", 14),
            ])
        );
        Ok(())
    }

    #[test]
    fn includes_both_refusal_cuts_and_repeated_recovery() -> Result<()> {
        let traces = baseline()?;
        for path in [
            "R1 R1",
            "F2 R2 R2",
            "F2 F0 R0 R0",
            "XG R2 F0",
            "F2 XH R0",
            "XG R2 S2 S2",
            "F2 XH R0 S0 S0",
        ] {
            assert!(traces.contains(path), "missing trace {path}");
        }
        Ok(())
    }
}
