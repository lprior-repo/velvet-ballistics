//! Reconstruct every expanded stage and ordered input from the authored pipelines.
//! This walk has no access to inferred dependency sets or stage metadata.
use super::*;
use crate::coverage::Ledger;

pub(super) fn required(source: &str) -> Check<Ledger> {
    let mut all = Ledger::default();
    for line in source.lines().filter_map(|s| s.strip_prefix("let ")) {
        let (dest, rhs) = line.split_once('=').ok_or("E_COVERAGE")?;
        let parts = split(rhs, "|>")?;
        let mut prev = None;
        let mut ordinal = 0usize;
        for (i, &part) in parts.iter().enumerate() {
            if i == 0 && !part.contains('(') {
                prev = Some(part.to_owned());
                continue;
            }
            let (op, mut args) = call(part)?;
            if let Some(name) = prev.as_deref() {
                args.insert(0, name);
            }
            let id = if Some(parts.len()) == i.checked_add(1) {
                dest.to_owned()
            } else {
                format!("{dest}.{ordinal}")
            };
            record(&mut all, &id, op, &args)?;
            prev = Some(id);
            ordinal = ordinal.checked_add(1).ok_or("E_SIZE")?;
        }
    }
    Ok(all)
}

fn record(all: &mut Ledger, id: &str, op: &str, args: &[&str]) -> Check<()> {
    all.add(format!("{id} op {op} {args:?}"))?;
    let names = match op {
        "barrier" | "first" | "priority" | "settle" | "any" | "all" | "merge" | "zip" => args,
        "quorum" => args.get(1..).ok_or("E_COVERAGE")?,
        "calc" | "publish" | "run" | "stream" | "traverse" | "fixpoint" | "levels"
        | "supervise" | "filter" | "map" | "partition" | "window" | "reduce" | "collect" => {
            args.get(..1).ok_or("E_COVERAGE")?
        }
        _ => return Err("E_COVERAGE"),
    };
    for (i, d) in names.iter().enumerate() {
        all.add(format!("{id} input {i} {d}"))?;
    }
    for d in names.iter().collect::<BTreeSet<_>>() {
        all.add(format!("{id} edge {d}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pipeline_and_child_identity() -> Check<()> {
        let src = "let a=in|>stream(2)|>collect()\nlet b=run(a,one)\nlet c=run(in,two)\n";
        for bad in [
            src.replace("run(a,one)", "run(in,one)"),
            src.replace("one", "two"),
            src.replace("stream(2)", "stream(3)"),
        ] {
            let mut p = Proof::new(10000)?;
            need(
                required(src)?.reconcile(required(&bad)?, &mut p).is_err(),
                "E_TEST",
            )?;
        }
        Ok(())
    }
}
