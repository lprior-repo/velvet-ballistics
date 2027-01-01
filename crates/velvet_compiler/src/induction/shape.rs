use super::{BAD, Check, Point, Proof, RANGE, Site, need};

pub(super) fn scope(site: &Site) -> Check<()> {
    let [_, _, expr] = site.key.address;
    need((expr > 0) == (site.key.point == Point::Acc), BAD)?;
    need((1..=64).contains(&site.variables.len()), BAD)?;
    for name in &site.variables {
        need((1..=1024).contains(&name.len()), BAD)?;
        if matches!(name.as_str(), "$k" | "$n" | "$r") {
            continue;
        }
        let path = name.strip_suffix("#len").unwrap_or(name);
        for part in path.split('.') {
            crate::ident(part)?;
        }
    }
    Ok(())
}

pub(super) fn base(width: usize, rows: &[&[i64]], p: &mut Proof) -> Check<()> {
    for i in 1..width {
        let mut projection = vec![0; width];
        *projection.get_mut(i).ok_or(BAD)? = 1;
        bounds(&projection, rows, p)?;
    }
    Ok(())
}

// Reserve MIN as an unrepresentable lower bound in this affine profile.
// A constant larger than MAX is rounded *down*, strengthening the obligation.
pub(super) fn bounds(value: &[i64], rows: &[&[i64]], p: &mut Proof) -> Check<()> {
    let (constant, terms) = value.split_first().ok_or(BAD)?;
    for sign in [1_i64, -1] {
        let shift = i128::from(*constant)
            .checked_mul(i128::from(sign))
            .ok_or(RANGE)?;
        let max = i128::from(i64::MAX);
        let offset = max.checked_add(shift).ok_or(RANGE)?.min(max);
        let mut goal = vec![i64::try_from(offset).map_err(|_| RANGE)?];
        for term in terms {
            goal.push(term.checked_mul(sign).ok_or(RANGE)?);
        }
        p.goal("inv.machine", rows, &goal)?;
    }
    Ok(())
}

pub(super) fn relevant(rows: &[super::Row]) -> Check<()> {
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        need(row.iter().skip(1).any(|&n| n != 0) && seen.insert(row), BAD)?;
    }
    Ok(())
}
