//! Check a finite joint adapter and supervisor model. All possible hidden
//! initializations belong to class zero. Each event fixes the public request,
//! clock, environment and public random input. Model completeness and faithful
//! encoding of total observations are host obligations.
use super::{Check, Json, check, mask, need};
use std::collections::BTreeMap;

const BAD: &str = "E_IFC_RELATION";

fn pair(value: &Json) -> Check<(&Json, &Json)> {
    let [a, b] = value.array()? else {
        return Err(BAD);
    };
    Ok((a, b))
}

fn events(list: &Json) -> Check<usize> {
    let names = list.array()?;
    need((1..=256).contains(&names.len()), BAD)?;
    let mut previous = "";
    for name in names {
        let id = name.text()?;
        need(id > previous && id.len() <= 1024, BAD)?;
        previous = id;
    }
    Ok(names.len())
}

fn quotient(states: &[Json], width: usize) -> Check<usize> {
    let count = states.len().checked_mul(width).ok_or(BAD)?;
    need((1..=65536).contains(&count), BAD)?;
    let mut classes = BTreeMap::new();
    for state in states {
        let (public, row) = pair(state)?;
        let class = mask(public)?;
        let edges = row.array()?;
        need(edges.len() == width, BAD)?;
        let mut signature = Vec::with_capacity(width);
        for edge in edges {
            let (output, successor) = pair(edge)?;
            let bytes = output.text()?;
            need(!bytes.is_empty() && bytes.len() <= 16384, BAD)?;
            let index = usize::try_from(successor.int()?).map_err(|_| BAD)?;
            let (next, _) = pair(states.get(index).ok_or(BAD)?)?;
            signature.push((bytes, mask(next)?));
        }
        if let Some(old) = classes.get(&class) {
            need(old == &signature, BAD)?;
        } else {
            classes.insert(class, signature);
        }
    }
    need(classes.contains_key(&0), BAD)?;
    Ok(count)
}

/// Check public labels and the finite C6 relational premise. Returns the
/// number of checked transitions, without claiming deployment equivalence.
///
/// # Errors
/// Reject a private label, omitted event, unknown successor or unequal
/// observation and successor class at any pair of related states.
pub fn public(source: &str, host: &str, policy: &str, adapters: &str) -> Check<usize> {
    need(check(source, host, policy)? == 0, BAD)?;
    let labels = Json::parse(policy)?;
    for key in ["result", "error", "trace"] {
        need(mask(labels.key(key)?)? == 0, BAD)?;
    }
    let relation = Json::parse(adapters)?;
    relation.keys(&["profile", "sources", "events", "states"])?;
    need(relation.key("profile")?.text()? == "vl-relation-1", BAD)?;
    let names = relation.key("sources")?.array()?;
    let expected = labels.key("sources")?.object()?;
    need(names.len() == expected.len(), BAD)?;
    for (key, name) in expected.keys().zip(names) {
        need(key == name.text()?, BAD)?;
    }
    quotient(
        relation.key("states")?.array()?,
        events(relation.key("events")?)?,
    )
}
