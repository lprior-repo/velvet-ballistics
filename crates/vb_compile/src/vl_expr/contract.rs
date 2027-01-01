use super::{BTreeMap, Expr, Ty, check, parse};
use crate::lattice::{Constraint, Value, parse_constraint};

/// Check a scalar output against both the host grant and the inline declaration.
///
/// # Errors
/// Refuses disjoint or widened declarations, unsupported types, unresolved
/// label alternatives and producers outside the declared set.
pub fn check_output(
    source: &str,
    env: &BTreeMap<String, Ty>,
    host: &Constraint,
    annotation: &str,
) -> Result<Ty, &'static str> {
    let allowed = host.narrow(&parse_constraint(annotation)?)?;
    let ty = check(source, env)?;
    let produced = match ty {
        Ty::Bool => Constraint::BOOL,
        Ty::Int(lo, hi) => Constraint::integer(lo, hi),
        Ty::Text(lo, hi) => Constraint::text(i64::from(lo), i64::from(hi)),
        _ => return Err("E_TYPE"),
    };
    if allowed.meet(&produced) != produced {
        if !matches!(ty, Ty::Text(..)) {
            return Err("E_UNPROVED");
        }
        labels(&parse::parse(source)?, &allowed)?;
    }
    Ok(ty)
}

fn labels(expr: &Expr, allowed: &Constraint) -> Result<(), &'static str> {
    let mut todo = vec![expr];
    while let Some(next) = todo.pop() {
        match next {
            Expr::Text(s) if allowed.admits(Value::Text(s)) => {}
            Expr::Call(op, args) if op == "ifelse" => {
                let [_, yes, no] = args.as_slice() else {
                    return Err("E_ARITY");
                };
                todo.extend([yes, no]);
            }
            _ => return Err("E_UNPROVED"),
        }
    }
    Ok(())
}
