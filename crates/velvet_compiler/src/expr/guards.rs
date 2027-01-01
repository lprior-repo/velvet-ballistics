use super::{Check, Env, Expr, Ty};

pub(super) fn narrow(tree: &Expr, env: &mut Env, truth: bool) -> Check<()> {
    let mut stack = vec![(tree, truth)];
    while let Some((node, yes)) = stack.pop() {
        let Expr::Call(name, args) = node else {
            continue;
        };
        match (name.as_str(), args.as_slice(), yes) {
            ("!", [x], _) => stack.push((x, !yes)),
            ("&&", [a, b], true) | ("||", [a, b], false) => stack.extend([(a, yes), (b, yes)]),
            (op, [Expr::Path(path), right], _) => restrict(env, path, op, right, yes)?,
            (op, [left, Expr::Path(path)], _) => {
                let flip = match op {
                    ">" => "<",
                    "<" => ">",
                    ">=" => "<=",
                    "<=" => ">=",
                    _ => op,
                };
                restrict(env, path, flip, left, yes)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn restrict(env: &mut Env, path: &str, op: &str, rhs: &Expr, truth: bool) -> Check<()> {
    let n = match rhs {
        Expr::Int(n) => *n,
        Expr::Call(name, args) if name == "neg" => {
            let [Expr::Int(i)] = args.as_slice() else {
                return Ok(());
            };
            i.checked_neg().ok_or("E_OVERFLOW")?
        }
        _ => return Ok(()),
    };
    let mut parts = path.split('.');
    let Some(root @ ("in" | "v")) = parts.next() else {
        return Ok(());
    };
    let mut ty = env.get_mut(root).ok_or("E_BINDING")?;
    for key in parts {
        let Ty::Record(fields) = ty else {
            return Err("E_TYPE");
        };
        ty = fields.get_mut(key).ok_or("E_FIELD")?;
    }
    if let Ty::Int(a, b) = ty {
        let (lo, hi) = bounds(*a, *b, op, n, truth);
        // Never use a contradiction to suppress static checks on an arm.
        if lo <= hi {
            *a = lo;
            *b = hi;
        }
    }
    Ok(())
}

fn bounds(lo: i64, hi: i64, op: &str, n: i64, yes: bool) -> (i64, i64) {
    // Clamp strict refinements at the machine endpoints. This only widens empty arms.
    let up = n.saturating_add(1);
    let down = n.saturating_sub(1);
    match (op, yes) {
        ("<", true) | (">=", false) => (lo, hi.min(down)),
        ("<=", true) | (">", false) => (lo, hi.min(n)),
        (">", true) | ("<=", false) => (lo.max(up), hi),
        (">=", true) | ("<", false) => (lo.max(n), hi),
        ("==", true) | ("!=", false) => (lo.max(n), hi.min(n)),
        ("!=", true) | ("==", false) if lo == n => (up, hi),
        ("!=", true) | ("==", false) if hi == n => (lo, down),
        _ => (lo, hi),
    }
}
