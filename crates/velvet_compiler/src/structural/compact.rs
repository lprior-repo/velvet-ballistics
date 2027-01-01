//! Rewrite the spelled-out form as one-line nodes, for the one semantic checker.
//! The caller expands the result again and requires the exact authored bytes.
use super::*;

/// Fold a spelled-out workflow into the one-line form.
///
/// # Errors
/// Refuse any line that the grammar of B2 does not allow at that position.
pub(crate) fn dense(source: &str) -> Check<String> {
    let mut lines = source.lines().peekable();
    let header = lines.next().ok_or(BAD)?;
    let [_, name, to, cap, root] = fields(header, "wf", ["v", "name", "to", "max_bytes", "root"])?;
    let mut out = format!("flow {name}({to},{cap},{root})\n");
    while let Some(head) = lines.next() {
        let text = if head.starts_with("const ") {
            head.to_owned()
        } else if head.starts_with("graph ") {
            let [g, arg, post, start] = fields(head, "graph", ["", "input", "result", "start"])?;
            format!("fn {g}(in:{arg})->{post}@{start}")
        } else {
            node(head, &mut lines)?
        };
        out.push_str(&text);
        out.push('\n');
        need(out.len() <= 1_048_576, "E_SIZE")?;
    }
    Ok(out)
}

fn node(head: &str, lines: &mut Reader<'_>) -> Check<String> {
    let [name, kind, uses, sets] = fields(head, "node", ["", "kind", "uses", "sets"])?;
    let mut annotated = bracket(uses)?;
    annotated.extend(bracket(sets)?);
    annotated.retain(|entry| entry.contains(':'));
    let label = if annotated.is_empty() {
        name.to_owned()
    } else {
        format!("{name}[{}]", annotated.join(","))
    };
    let mut rows = Vec::new();
    while let Some(row) = lines.peek().and_then(|s| s.strip_prefix("  ")) {
        rows.push(row);
        lines.next();
    }
    Ok(format!("{label}: {}", body(kind, &rows)?))
}

fn body(kind: &str, rows: &[&str]) -> Check<String> {
    let (first, rest) = rows.split_first().ok_or(BAD)?;
    match (kind, rest) {
        ("pass", []) => {
            let text = route(&tokens(first, "pass")?)?;
            let bare = text.starts_with("let ");
            Ok(if bare { text } else { format!("pass {text}") })
        }
        ("succeed", []) => call("return ", first, "succeed", ["out"], ""),
        ("fail", []) => call("fail(", first, "fail", ["err", "cause"], ")"),
        ("wait", []) => wait(first),
        ("report_fail", []) => {
            let keys = ["target", "caps", "to", "value"];
            call("report(", first, "report", keys, ")")
        }
        ("choice", _) => choice(rows),
        _ => action(kind, rows),
    }
}

fn call<const N: usize>(
    open: &str,
    row: &str,
    op: &str,
    keys: [&str; N],
    close: &str,
) -> Check<String> {
    Ok(format!("{open}{}{close}", fields(row, op, keys)?.join(",")))
}

fn wait(row: &str) -> Check<String> {
    let [time, next] = fields(row, "wait", ["", "next"])?;
    let (mode, value) = time.split_once('=').ok_or(BAD)?;
    let op = match mode {
        "dur" => "wait",
        "until" => "until",
        _ => return Err(BAD),
    };
    Ok(format!("{op}({value}) -> {next}"))
}

fn route(parts: &[&str]) -> Check<String> {
    let (set, exit) = parts.split_first().ok_or(BAD)?;
    let set = named(set, "set")?
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or(BAD)?;
    match (set, exit) {
        (_, [next]) if next.starts_with("next=") => {
            let next = named(next, "next")?;
            Ok(if set.is_empty() {
                format!("-> {next}")
            } else {
                format!("let {set} -> {next}")
            })
        }
        ("", [out]) => Ok(format!("return {}", named(out, "succeed")?)),
        ("", [code, cause]) => {
            let (code, cause) = (named(code, "fail")?, named(cause, "cause")?);
            Ok(format!("fail({code},{cause})"))
        }
        _ => Err("E_SETS"),
    }
}

fn choice(rows: &[&str]) -> Check<String> {
    let (last, guarded) = rows.split_last().ok_or(BAD)?;
    let mut arms = Vec::new();
    for row in guarded {
        let parts = tokens(row, "when")?;
        let (cond, exit) = parts.split_first().ok_or(BAD)?;
        let guard = parens(named(cond, "cond")?)?;
        arms.push(format!("{guard}=>{}", route(exit)?));
    }
    arms.push(format!("_=>{}", route(&tokens(last, "else")?)?));
    Ok(format!("case{{{}}}", arms.join(",")))
}

fn action(kind: &str, rows: &[&str]) -> Check<String> {
    let at = rows
        .iter()
        .position(|row| row.starts_with("ok "))
        .ok_or(BAD)?;
    let (head, tail) = rows.split_at_checked(at).ok_or(BAD)?;
    let (ok, handlers) = tail.split_first().ok_or(BAD)?;
    let mut text = operation(kind, head)?;
    text.push_str(&format!(" ok {}", route(&tokens(ok, "ok")?)?));
    for row in handlers {
        text.push_str(&call(" err(", row, "err", ["on", "class", "next"], ")")?);
    }
    Ok(text)
}

fn operation(kind: &str, rows: &[&str]) -> Check<String> {
    let (first, rest) = rows.split_first().ok_or(BAD)?;
    match (kind, rest) {
        ("task", _) => {
            let keys = ["mode", "act", "caps", "to", "hb", "idem", "token", "args"];
            Ok(call("task(", first, "invoke", keys, ")")? + &retries(rest)?)
        }
        ("http", _) => {
            let keys = [
                "m", "target", "path", "caps", "secret", "to", "hb", "idem", "hdr", "qry", "body",
            ];
            Ok(call("http(", first, "http", keys, ")")? + &retries(rest)?)
        }
        ("observe", []) => call("observe(", first, "observe", ["kind"], ")"),
        ("loop", []) => {
            let keys = ["max", "init", "graph", "until", "exhausted"];
            let [max, init, graph, until, end] = fields(first, "loop", keys)?;
            let until = parens(until)?;
            Ok(format!("loop({max},{init},{graph},{until},{end})"))
        }
        ("parallel", _) => {
            let mut branches = Vec::new();
            for row in rows {
                let [id, graph, arg] = fields(row, "branch", ["id", "graph", "arg"])?;
                branches.push(format!("{id}={graph}({arg})"));
            }
            Ok(format!("parallel({})", branches.join(",")))
        }
        ("map", [source, selector, batch, processor, sink]) => {
            mapping([first, source, selector, batch, processor, sink])
        }
        _ => Err(BAD),
    }
}

fn retries(rows: &[&str]) -> Check<String> {
    let mut text = String::new();
    for row in rows {
        if *row == "retry none" {
            continue;
        }
        text.push_str(&if row.starts_with("ratelimit ") {
            call(" rate(", row, "ratelimit", ["on", "wait", "max_waits"], ")")?
        } else {
            let keys = ["on", "max", "int", "bo", "cap", "jit"];
            call(" retry(", row, "retry", keys, ")")?
        });
    }
    Ok(text)
}

fn mapping([head, source, selector, batch, processor, sink]: [&str; 6]) -> Check<String> {
    let keys = ["mode", "label", "max_items", "conc", "tol_cnt", "tol_pct"];
    let source = if source.starts_with("items ") {
        call("items(", source, "items", ["value"], ")")?
    } else {
        call(
            "source(",
            source,
            "source",
            ["id", "caps", "to", "args"],
            ")",
        )?
    };
    let batch = if batch == "batcher none" {
        "none".to_owned()
    } else {
        call(
            "batch(",
            batch,
            "batcher",
            ["max_items", "max_bytes", "input"],
            ")",
        )?
    };
    let sink = if sink == "sink collect" {
        "collect".to_owned()
    } else {
        call("sink(", sink, "sink", ["id", "caps", "to"], ")")?
    };
    let [selector] = fields(selector, "selector", ["value"])?;
    let [graph] = fields(processor, "processor", ["graph"])?;
    let head = call("map(", head, "map", keys, ",")?;
    Ok(format!("{head}{source},{selector},{batch},{graph},{sink})"))
}
