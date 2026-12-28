//! Project the checked snapshots in the retry model runner's scratch directory.
//! Only emit the combined replay input after both configurations pass.
#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
// step-domain width, first and second insertions, mode, candidate, result, post[0], post[1].
type Row = [u8; 8];

fn prepare(work: &Path, dir: &Path, cfg: &str) -> Result<()> {
    fs::create_dir(dir)?;
    let spec = fs::read_to_string(work.join("baseline/RetryJournal.tla"))?;
    // Both arms are instrumented in the wrapper. Review changes to Next or Spec.
    let normalized = spec.split_whitespace().collect::<Vec<_>>().join(" ");
    let actions = concat!(
        r"\E e \in ActionFailedEvents : \/ AppendUnpersisted(e) ",
        r"\/ AppendQueuedUnpersisted(e) Spec == Init /\ [][Next]_vars"
    );
    let block = normalized
        .split_once(" Next == ")
        .and_then(|(_, tail)| tail.split_once(" TypeOK == "))
        .map(|(body, _)| body);
    if block != Some(actions) {
        return Err("RetryJournal action set changed, review projection".into());
    }
    fs::write(dir.join("RetryJournal.tla"), spec)?;
    fs::write(
        dir.join("RetryJournalProjection.tla"),
        include_str!("RetryJournalProjection.tla"),
    )?;
    let config = fs::read_to_string(work.join(format!("{cfg}.cfg")))?;
    let suffix = config
        .strip_prefix("SPECIFICATION Spec\n")
        .ok_or("unexpected specification")?;
    fs::write(
        dir.join("projection.cfg"),
        format!("SPECIFICATION ProjectedSpec\n{suffix}"),
    )?;
    Ok(())
}

fn run_tlc(dir: &Path, jar: &Path) -> Result<String> {
    let options = [
        "-XX:+UseParallelGC",
        "-XX:ActiveProcessorCount=1",
        "-Xmx384m",
        "-cp",
    ];
    let output = Command::new("java")
        .current_dir(dir)
        .args(options)
        .arg(jar)
        .args(["tlc2.TLC", "-workers", "1", "-seed", "0", "-fp", "0"])
        .args(["-config", "projection.cfg", "RetryJournalProjection"])
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    if !output.status.success() {
        eprintln!("{text}{}", String::from_utf8_lossy(&output.stderr));
        return Err(format!("TLC projection failed with {}", output.status).into());
    }
    Ok(text)
}

fn parse(text: &str) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for line in text.lines().filter(|line| line.contains("retry-v1")) {
        let fields = line
            .strip_prefix("<<\"retry-v1\", ")
            .and_then(|s| s.strip_suffix(">>"))
            .ok_or("malformed TLC row")?;
        let values = fields
            .split(", ")
            .map(str::parse::<u8>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows.push(values.try_into().map_err(|_| "expected eight fields")?);
    }
    rows.sort_unstable();
    Ok(rows)
}

fn project(work: &Path, jar: &Path, cfg: &str, generated: u32, distinct: u32) -> Result<Vec<Row>> {
    let dir = work.join("projection").join(cfg);
    prepare(work, &dir, cfg)?;
    let text = run_tlc(&dir, jar)?;
    let counts = format!(
        "{generated} states generated, {distinct} distinct states found, 0 states left on queue."
    );
    if !text
        .lines()
        .any(|line| line == "Model checking completed. No error has been found.")
        || !text.lines().any(|line| line == counts)
    {
        return Err(
            format!("{cfg} missing completion or unexpected graph, expected {counts}").into(),
        );
    }
    println!("{cfg} {counts}");
    parse(&text)
}

fn transition(width: u8, [first, second]: [u8; 2], mode: u8, candidate: u8) -> Row {
    let mut left = 0;
    let mut right = 0;
    for stored in [first, second] {
        match stored {
            0 => (),
            1..=8 => left = stored,
            _ => right = stored,
        }
    }
    if candidate > 8 && left == 0 && right == 0 {
        return [width, first, second, mode, candidate, 4, left, right];
    }
    let slot = if candidate <= 8 {
        &mut left
    } else {
        &mut right
    };
    let result = if *slot == 0 {
        *slot = candidate;
        1
    } else if mode == 1 && *slot == candidate {
        2
    } else {
        3
    };
    [width, first, second, mode, candidate, result, left, right]
}

// Generate insertion-only histories. Sequence 1 only goes in behind sequence 0.
// A queued append may accept an existing row only on an exact match.
fn expected(width: u8) -> Vec<Row> {
    let mut histories = vec![[0, 0]];
    let codes: Vec<u8> = (1..=16).filter(|c| width == 2 || c % 2 == 1).collect();
    for &first in codes.iter().filter(|code| **code <= 8) {
        histories.push([first, 0]);
        for &second in codes.iter().filter(|code| **code > 8) {
            histories.push([first, second]);
        }
    }
    let mut rows = Vec::new();
    for [first, second] in histories {
        for mode in [0, 1] {
            for &candidate in &codes {
                rows.push(transition(width, [first, second], mode, candidate));
            }
        }
    }
    rows
}

fn check(rows: &[Row], oracle: &[Row]) -> Result<()> {
    if rows.len() != oracle.len() {
        return Err(format!("expected {} rows, found {}", oracle.len(), rows.len()).into());
    }
    if let Some((actual, expected)) = rows.iter().zip(oracle).find(|(a, b)| a != b) {
        return Err(format!("TLC projection {actual:?}, expected {expected:?}").into());
    }
    Ok(())
}

fn mutate(rows: &[Row], replacements: &[(Row, Row)]) -> Result<Vec<Row>> {
    let mut mutated = rows.to_vec();
    for (before, after) in replacements {
        let slot = mutated
            .iter_mut()
            .find(|r| **r == *before)
            .ok_or_else(|| format!("missing control input {before:?}"))?;
        *slot = *after;
    }
    mutated.sort_unstable();
    Ok(mutated)
}

// Preserve row and outcome counts in each mutation. A totals-only check
// would miss every one of these errors.
fn controls(rows: &[Row], oracle: &[Row], w: u8) -> Result<()> {
    let exact = [w, 1, 0, 1, 1, 2, 1, 0];
    let conflict = [w, 1, 0, 1, 3, 3, 1, 0];
    let probes: [(&str, &[(Row, Row)]); 4] = [
        (
            "swapped outcomes",
            &[
                (exact, [w, 1, 0, 1, 1, 3, 1, 0]),
                (conflict, [w, 1, 0, 1, 3, 2, 1, 0]),
            ],
        ),
        ("repeated input", &[([w, 1, 0, 1, 5, 3, 1, 0], conflict)]),
        (
            "changed neighbor",
            &[([w, 1, 9, 1, 1, 2, 1, 9], [w, 1, 9, 1, 1, 2, 1, 11])],
        ),
        (
            "accepted gap",
            &[([w, 0, 0, 0, 9, 4, 0, 0], [w, 0, 0, 0, 9, 1, 0, 9])],
        ),
    ];
    for (label, replacements) in probes {
        let mutated = mutate(rows, replacements)?;
        if check(&mutated, oracle).is_ok() {
            return Err(format!("missed {label} at width {w}").into());
        }
        println!("Width {w} detected {label}");
    }
    Ok(())
}

fn validate(width: u8, rows: &[Row], totals: [usize; 4]) -> Result<()> {
    let oracle = expected(width);
    check(rows, &oracle)?;
    controls(rows, &oracle, width)?;
    let counts = [1, 2, 3, 4].map(|kind| {
        rows.iter()
            .filter(|[_, _, _, _, _, result, _, _]| *result == kind)
            .count()
    });
    if counts != totals {
        return Err(format!("Width {width} unexpected outcome counts {counts:?}").into());
    }
    println!(
        "Width {width} {} rows, [inserted, exact, rejected, gap] = {counts:?}",
        rows.len()
    );
    Ok(())
}

fn main() -> Result<()> {
    use std::fmt::Write;
    let mut args = env::args_os().skip(1);
    let path = args
        .next()
        .ok_or("pass the retry model scratch directory")?;
    if args.next().is_some() {
        return Err("pass only the retry model scratch directory".into());
    }
    let jar = fs::canonicalize(env::var_os("TLA2TOOLS_JAR").ok_or("missing TLA2TOOLS_JAR")?)?;
    let work = Path::new(&path);
    let root = work.join("projection");
    fs::create_dir(&root)?;
    let mut traces = String::new();
    for (width, cfg, generated, distinct, totals) in [
        (1, "RetryJournal", 6929, 433, [40, 36, 252, 8]),
        (2, "RetryJournal_test", 87073, 2721, [144, 136, 2040, 16]),
    ] {
        let rows = project(work, &jar, cfg, generated, distinct)?;
        validate(width, &rows, totals)?;
        for [width, a, b, mode, e, result, left, right] in rows {
            writeln!(traces, "{width} {a} {b} {mode} {e} {result} {left} {right}")?;
        }
    }
    fs::write(root.join("retry-journal-traces.txt"), traces)?;
    Ok(())
}
