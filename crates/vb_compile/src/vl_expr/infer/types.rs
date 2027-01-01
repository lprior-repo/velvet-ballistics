use super::{Checked, Env, Ty};

pub(super) fn environment(env: &Env) -> Checked<()> {
    let mut left = 4096_u32;
    for (name, ty) in env {
        if name.len() > 714 || !name.split('.').all(identifier) {
            return Err("E_FIELD");
        }
        let root = name.split('.').next().ok_or("E_BINDING")?;
        if matches!(root, "x" | "a") {
            return Err("E_BINDING");
        }
        for (i, _) in name.match_indices('.') {
            let prefix = name.get(..i).ok_or("E_FIELD")?;
            if env.contains_key(prefix) {
                return Err("E_BINDING");
            }
        }
        size(ty, 16, &mut left)?;
    }
    Ok(())
}

pub(super) fn validate(ty: &Ty) -> Checked<()> {
    size(ty, 16, &mut 4096).map(|_| ())
}

fn size(ty: &Ty, depth: u8, left: &mut u32) -> Checked<u32> {
    let next = depth.checked_sub(1).ok_or("E_DEPTH")?;
    *left = left.checked_sub(1).ok_or("E_BUDGET")?;
    match ty {
        Ty::Bool => Ok(1),
        Ty::Int(lo, hi) if lo <= hi => Ok(8),
        Ty::Text(lo, hi) if lo <= hi => hi.checked_add(4).ok_or("E_SIZE"),
        Ty::List(item, lo, hi) if lo <= hi => size(item, next, left)?
            .checked_mul(*hi)
            .and_then(|n| n.checked_add(4))
            .ok_or("E_SIZE"),
        Ty::Option(item) => size(item, next, left)?.checked_add(2).ok_or("E_SIZE"),
        Ty::Record(fields) if fields.len() <= 64 => fields_size(fields, next, left),
        _ => Err("E_DOMAIN"),
    }
}

fn fields_size(fields: &Env, next: u8, left: &mut u32) -> Checked<u32> {
    let mut sum = 0_u32;
    for (key, field) in fields {
        if !identifier(key) {
            return Err("E_FIELD");
        }
        sum = sum.checked_add(size(field, next, left)?).ok_or("E_SIZE")?;
    }
    Ok(sum)
}

// Hulls are upper bounds on the union. They can prove containment, never permission.
pub(super) fn join(first: &Ty, second: &Ty) -> Checked<Ty> {
    match (first, second) {
        (Ty::Bool, Ty::Bool) => Ok(Ty::Bool),
        (Ty::Int(l, h), Ty::Int(x, y)) => Ok(Ty::Int(*l.min(x), *h.max(y))),
        (Ty::Text(l, h), Ty::Text(x, y)) => Ok(Ty::Text(*l.min(x), *h.max(y))),
        (Ty::List(lhs, l, h), Ty::List(rhs, x, y)) => {
            Ok(Ty::List(Box::new(join(lhs, rhs)?), *l.min(x), *h.max(y)))
        }
        (Ty::Option(lhs), Ty::Option(rhs)) => Ok(Ty::Option(Box::new(join(lhs, rhs)?))),
        (Ty::Record(left), Ty::Record(right)) if left.len() == right.len() => {
            let mut fields = Env::new();
            for (key, lhs) in left {
                let rhs = right.get(key).ok_or("E_TYPE")?;
                if fields.insert(key.clone(), join(lhs, rhs)?).is_some() {
                    return Err("E_FIELD");
                }
            }
            Ok(Ty::Record(fields))
        }
        _ => Err("E_TYPE"),
    }
}

fn identifier(name: &str) -> bool {
    name.len() <= 64
        && !name.ends_with("__")
        && !matches!(name, "true" | "false" | "null" | "unit")
        && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
