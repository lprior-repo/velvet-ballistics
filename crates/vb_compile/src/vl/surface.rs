//! Only the condition is variable. All other bytes are owned by the host.
use super::{Check, NAMES, parse};

const HEAD: &str =
    "wf name=qa1 to=1s max_bytes=1024 start=g\nnode g kind=choice uses=[] sets=[]\n  when cond=(";
const TAIL: &str = ") succeed=true\n  else succeed=false\n";

fn term(mask: u8) -> String {
    let names = NAMES
        .iter()
        .enumerate()
        .filter(|(i, _)| mask & (1 << i) != 0)
        .map(|(_, name)| format!("in.{name}"))
        .collect::<Vec<_>>();
    let text = names.join("||");
    if names.len() == 1 {
        text
    } else {
        format!("({text})")
    }
}

pub(super) fn render(clauses: &[u8]) -> String {
    let expr = clauses
        .iter()
        .copied()
        .map(term)
        .collect::<Vec<_>>()
        .join("&&");
    format!("{HEAD}{expr}{TAIL}")
}

pub(super) fn read(source: &str) -> Check<super::Clauses> {
    if source.len() > super::SOURCE_BYTES {
        return Err("E_SIZE".into());
    }
    let expr = source
        .strip_prefix(HEAD)
        .and_then(|s| s.strip_suffix(TAIL))
        .ok_or("E_FRAME")?;
    if expr.split("&&").count() > super::MAX_CLAUSES {
        return Err("E_CLAUSES".into());
    }
    let terms = normalize(expr)?;
    let clauses = parse(&format!("qa1 {terms}"))?;
    if render(&clauses) != source {
        return Err("E_CANON".into());
    }
    Ok(clauses)
}

fn normalize(expr: &str) -> Check<String> {
    let terms = expr
        .split("&&")
        .map(|part| {
            if part.split("||").count() > NAMES.len() {
                return Err("E_WIDTH");
            }
            part.trim_matches(['(', ')'])
                .split("||")
                .map(|word| word.strip_prefix("in.").ok_or("E_INPUT"))
                .collect::<Result<Vec<_>, _>>()
                .map(|v| v.join("|"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(terms.join(" "))
}
