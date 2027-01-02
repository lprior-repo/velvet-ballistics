//! Shortest-path proofs for bounds between fields of one record.
use std::collections::{BTreeMap, BTreeSet};

use crate::ast::RelOp;
use crate::diag::Phase;

use super::{Range, Sibling};

const INF: i128 = i128::MAX / 4;

/// Decide whether all `required` sibling constraints follow from `assumed`.
/// Difference constraints use Bellman-Ford, so cycles and transitive bounds are
/// handled without approximation. `!=` is proved only when both ordered cases
/// follow; an independent disequality needs a value-level case split.
pub(crate) fn implies(
    fields: &BTreeMap<String, Range>,
    assumed: &BTreeMap<String, Vec<Sibling>>,
    required: &BTreeMap<String, Vec<Sibling>>,
) -> Phase<bool> {
    let names: BTreeSet<String> = fields
        .keys()
        .cloned()
        .chain(assumed.values().flatten().map(|bound| bound.field.clone()))
        .chain(required.values().flatten().map(|bound| bound.field.clone()))
        .collect();
    if names.len() > super::MAX_DEPTH {
        return Err(super::unproved(super::no_span(), "sibling depth"));
    }
    let ids: BTreeMap<String, usize> = names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.clone(), index))
        .collect();
    let mut edges = Vec::new();
    for (field, bounds) in assumed {
        let Some(&from) = ids.get(field) else {
            continue;
        };
        for bound in bounds {
            let Some(&to) = ids.get(&bound.field) else {
                continue;
            };
            add_ordered_edges(&mut edges, from, to, bound.op, 0);
        }
    }
    // Field interval bounds constrain each variable relative to a zero node.
    let zero = names.len();
    let count = zero
        .checked_add(1)
        .ok_or_else(|| super::unproved(super::no_span(), "sibling size"))?;
    for (name, range) in fields {
        let Some(&id) = ids.get(name) else { continue };
        edges.push((zero, id, i128::from(range.hi)));
        edges.push((id, zero, -i128::from(range.lo)));
    }
    let distance = shortest_paths(count, zero, &edges)?;
    for (field, bounds) in required {
        let Some(&from) = ids.get(field) else {
            return Ok(false);
        };
        for bound in bounds {
            let Some(&to) = ids.get(&bound.field) else {
                return Ok(false);
            };
            if !proves_ordered(&distance, from, to, bound.op, 0) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn add_ordered_edges(
    edges: &mut Vec<(usize, usize, i128)>,
    from: usize,
    to: usize,
    op: RelOp,
    delta: i64,
) {
    let delta = i128::from(delta);
    match op {
        RelOp::Eq => {
            edges.push((from, to, delta));
            edges.push((to, from, -delta));
        }
        RelOp::Le | RelOp::Lt => edges.push((to, from, -delta - i128::from(op == RelOp::Lt))),
        RelOp::Ge | RelOp::Gt => edges.push((from, to, delta + i128::from(op == RelOp::Gt))),
        RelOp::Ne => {}
    }
}

fn proves_ordered(distance: &[Vec<i128>], from: usize, to: usize, op: RelOp, delta: i64) -> bool {
    let delta = i128::from(delta);
    let upper = distance
        .get(to)
        .and_then(|row| row.get(from))
        .copied()
        .unwrap_or(INF);
    let lower = distance
        .get(from)
        .and_then(|row| row.get(to))
        .copied()
        .unwrap_or(INF);
    match op {
        RelOp::Eq => upper <= delta && lower <= -delta,
        RelOp::Le => upper <= delta,
        RelOp::Lt => upper < delta,
        RelOp::Ge => lower <= -delta,
        RelOp::Gt => lower < -delta,
        RelOp::Ne => upper < delta || lower < -delta,
    }
}

/// All-pairs shortest paths. Edge `(a,b,w)` means `x_b <= x_a + w`.
fn shortest_paths(
    count: usize,
    _zero: usize,
    edges: &[(usize, usize, i128)],
) -> Phase<Vec<Vec<i128>>> {
    let mut distance = vec![vec![INF; count]; count];
    for (index, row) in distance.iter_mut().enumerate() {
        row[index] = 0;
    }
    for &(from, to, weight) in edges {
        let Some(row) = distance.get_mut(from) else {
            return Err(super::unproved(super::no_span(), "sibling index"));
        };
        let Some(slot) = row.get_mut(to) else {
            return Err(super::unproved(super::no_span(), "sibling index"));
        };
        *slot = (*slot).min(weight);
    }
    for via in 0..count {
        for from in 0..count {
            let Some(left) = distance.get(from).and_then(|row| row.get(via)).copied() else {
                return Err(super::unproved(super::no_span(), "sibling index"));
            };
            if left == INF {
                continue;
            }
            for to in 0..count {
                let Some(right) = distance.get(via).and_then(|row| row.get(to)).copied() else {
                    return Err(super::unproved(super::no_span(), "sibling index"));
                };
                if right == INF {
                    continue;
                }
                let candidate = left
                    .checked_add(right)
                    .ok_or_else(|| super::unproved(super::no_span(), "sibling arithmetic"))?;
                let Some(slot) = distance.get_mut(from).and_then(|row| row.get_mut(to)) else {
                    return Err(super::unproved(super::no_span(), "sibling index"));
                };
                *slot = (*slot).min(candidate);
            }
        }
    }
    if (0..count).any(|index| distance[index][index] < 0) {
        return Ok(Vec::new());
    }
    Ok(distance)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bound(op: RelOp, field: &str) -> Sibling {
        Sibling {
            op,
            field: field.to_owned(),
        }
    }

    #[test]
    fn transitive_sibling_bound_is_proved() {
        let fields = BTreeMap::from([
            ("a".to_owned(), Range { lo: 0, hi: 10 }),
            ("b".to_owned(), Range { lo: 0, hi: 10 }),
            ("c".to_owned(), Range { lo: 0, hi: 10 }),
        ]);
        let assumed = BTreeMap::from([
            ("a".to_owned(), vec![bound(RelOp::Le, "b")]),
            ("b".to_owned(), vec![bound(RelOp::Le, "c")]),
        ]);
        let required = BTreeMap::from([("a".to_owned(), vec![bound(RelOp::Le, "c")])]);
        assert_eq!(implies(&fields, &assumed, &required).ok(), Some(true));
    }
}
