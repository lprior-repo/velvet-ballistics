// Line-oriented trace format for wait-sim schedules.
//
//   wait-sim-v1
//   revision <token>
//   seed <u64>
//   config max_ops=24 workflow=consecutive_waits policy=strict journal=fjall
//   op <index> <Submit|Tick|FireFirst|FireSecond|ArmRefusal|Reopen>   (one per op)
//   divergence <index> <one-line reason>                             (failures only)
//   expected <one-line debug of the model step>
//   actual <one-line debug of the production step>

const TRACE_HEADER: &str = "wait-sim-v1";
const TRACE_CONFIG: &str =
    "config max_ops=24 workflow=consecutive_waits policy=strict journal=fjall";
// Scheduled ops are at most 24. An artifact also records the bounded heal suffix.
const TRACE_MAX_OPS: usize = 24 + HEAL_BOUND;

#[derive(Debug, PartialEq, Eq)]
struct ParsedDivergence {
    index: usize,
    reason: String,
    expected: String,
    actual: String,
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedTrace {
    revision: String,
    seed: u64,
    ops: Vec<Op>,
    divergence: Option<ParsedDivergence>,
}

fn render_trace(
    revision: &str,
    seed: u64,
    ops: &[Op],
    divergence: Option<&Divergence>,
) -> Result<String, std::fmt::Error> {
    use std::fmt::Write as _;
    let mut out = String::new();
    writeln!(out, "{TRACE_HEADER}")?;
    writeln!(out, "revision {revision}")?;
    writeln!(out, "seed {seed}")?;
    writeln!(out, "{TRACE_CONFIG}")?;
    for (index, op) in ops.iter().enumerate() {
        writeln!(out, "op {index} {}", op.name())?;
    }
    if let Some(divergence) = divergence {
        let one_line = |text: String| text.replace(['\n', '\r'], " ");
        writeln!(
            out,
            "divergence {} {}",
            divergence.index,
            one_line(divergence.reason.clone())
        )?;
        writeln!(
            out,
            "expected {}",
            one_line(format!("{:?}", divergence.expected))
        )?;
        writeln!(
            out,
            "actual {}",
            one_line(format!("{:?}", divergence.actual))
        )?;
    }
    Ok(out)
}

fn parse_index(text: &str, what: &str) -> Result<usize, String> {
    text.parse::<usize>()
        .map_err(|error| format!("{what} is not an index: {error}"))
}

fn parse_trace(text: &str) -> Result<ParsedTrace, String> {
    let mut lines = text.lines();
    if lines.next() != Some(TRACE_HEADER) {
        return Err("missing wait-sim-v1 header".to_owned());
    }
    let revision = lines
        .next()
        .and_then(|line| line.strip_prefix("revision "))
        .filter(|value| !value.is_empty() && !value.contains(char::is_whitespace))
        .ok_or_else(|| "missing or malformed revision line".to_owned())?
        .to_owned();
    let seed = lines
        .next()
        .and_then(|line| line.strip_prefix("seed "))
        .ok_or_else(|| "missing seed line".to_owned())?
        .parse::<u64>()
        .map_err(|error| format!("malformed seed: {error}"))?;
    if lines.next() != Some(TRACE_CONFIG) {
        return Err("missing or mismatched config line".to_owned());
    }
    let mut ops = Vec::new();
    let mut pending = lines.next();
    while let Some(line) = pending {
        let Some(rest) = line.strip_prefix("op ") else {
            break;
        };
        let (index, name) = rest
            .split_once(' ')
            .ok_or_else(|| format!("malformed op line {line:?}"))?;
        if parse_index(index, "op index")? != ops.len() {
            return Err(format!(
                "op index {index} is not contiguous at {}",
                ops.len()
            ));
        }
        let op = Op::parse(name).ok_or_else(|| format!("unknown op {name:?}"))?;
        ops.push(op);
        if ops.len() > TRACE_MAX_OPS {
            return Err(format!("more than {TRACE_MAX_OPS} ops"));
        }
        pending = lines.next();
    }
    let divergence = match pending {
        None => None,
        Some(line) => {
            let rest = line
                .strip_prefix("divergence ")
                .ok_or_else(|| format!("unexpected line {line:?}"))?;
            let (index, reason) = rest
                .split_once(' ')
                .ok_or_else(|| "divergence line has no reason".to_owned())?;
            let index = parse_index(index, "divergence index")?;
            if index >= ops.len() {
                return Err(format!("divergence index {index} is past the last op"));
            }
            let expected = lines
                .next()
                .and_then(|line| line.strip_prefix("expected "))
                .ok_or_else(|| "missing expected line".to_owned())?;
            let actual = lines
                .next()
                .and_then(|line| line.strip_prefix("actual "))
                .ok_or_else(|| "missing actual line".to_owned())?;
            Some(ParsedDivergence {
                index,
                reason: reason.to_owned(),
                expected: expected.to_owned(),
                actual: actual.to_owned(),
            })
        }
    };
    if let Some(extra) = lines.next() {
        return Err(format!("trailing garbage {extra:?}"));
    }
    Ok(ParsedTrace {
        revision,
        seed,
        ops,
        divergence,
    })
}

#[test]
fn wait_sim_dst_trace_parser_round_trips_regression_format() -> TestCaseResult {
    let ops = [Op::Submit, Op::Tick, Op::Reopen];
    let text = render_trace("abc123", 9, &ops, None)
        .map_err(|error| TestCaseError::fail(error.to_string()))?;
    let parsed = parse_trace(&text).map_err(TestCaseError::fail)?;
    prop_assert_eq!(parsed.ops, ops.to_vec());
    prop_assert_eq!(parsed.seed, 9);
    prop_assert_eq!(parsed.revision, "abc123");
    prop_assert!(parsed.divergence.is_none());
    Ok(())
}

#[test]
fn wait_sim_dst_trace_parser_rejects_malformed_input() -> TestCaseResult {
    let good = "wait-sim-v1\nrevision r\nseed 0\n".to_owned() + TRACE_CONFIG + "\nop 0 Submit\n";
    prop_assert!(parse_trace(&good).is_ok());
    let cases = [
        (
            "missing header",
            good.replacen("wait-sim-v1", "wait-sim-v2", 1),
        ),
        ("unknown op", good.replace("op 0 Submit", "op 0 Explode")),
        (
            "non-contiguous op",
            good.replace("op 0 Submit", "op 1 Submit"),
        ),
        ("trailing garbage", format!("{good}junk here\n")),
        ("blank line", format!("{good}\n")),
        ("config drift", good.replace("max_ops=24", "max_ops=25")),
        (
            "divergence past end",
            format!("{good}divergence 5 x\nexpected e\nactual a\n"),
        ),
        (
            "divergence without actual",
            format!("{good}divergence 0 x\nexpected e\n"),
        ),
    ];
    for (name, text) in cases {
        prop_assert!(
            parse_trace(&text).is_err(),
            "accepted malformed input: {name}"
        );
    }
    Ok(())
}
