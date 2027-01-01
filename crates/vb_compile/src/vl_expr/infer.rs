//! Conservative inference over the parser's closed expression tree.
use super::Expr;
use std::collections::BTreeMap;

mod fold;
mod ops;
#[cfg(test)]
mod tests;
mod types;

type Checked<T> = Result<T, &'static str>;
type Env = BTreeMap<String, Ty>;

/// Inclusive integer, byte-length and list-length bounds. Records are closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ty {
    Int(i64, i64),
    Bool,
    Text(u32, u32),
    List(Box<Ty>, u32, u32),
    Record(BTreeMap<String, Ty>),
    Option(Box<Ty>),
}

#[derive(Clone, Copy)]
struct Scope<'a> {
    env: &'a Env,
    item: Option<&'a Ty>,
    acc: Option<&'a Ty>,
}

struct Checker {
    left: u32,
}

/// Prove type compatibility and conservative output bounds without executing the expression.
///
/// # Errors
/// Reject malformed domains, unbound names, unsupported forms, possible arithmetic
/// faults, unproved accumulator invariants and values exceeding the checking limits.
pub(super) fn infer(expr: &Expr, env: &BTreeMap<String, Ty>) -> Result<Ty, &'static str> {
    types::environment(env)?;
    let scope = Scope {
        env,
        item: None,
        acc: None,
    };
    Checker { left: 8192 }.visit(expr, scope, 10)
}

fn resolve<'a>(path: &str, scope: Scope<'a>) -> Checked<&'a Ty> {
    check_root(path)?;
    let mut parts = path.split('.');
    let root = parts.next().ok_or("E_BINDING")?;
    let mut ty = match root {
        "x" => scope.item.ok_or("E_BINDING")?,
        "a" => scope.acc.ok_or("E_BINDING")?,
        _ => match scope.env.get(root) {
            Some(base) => base,
            None => return scope.env.get(path).ok_or("E_BINDING"),
        },
    };
    for part in parts {
        let Ty::Record(fields) = ty else {
            return Err("E_FIELD");
        };
        ty = fields.get(part).ok_or("E_FIELD")?;
    }
    Ok(ty)
}

fn below(depth: u8) -> Checked<u8> {
    depth.checked_sub(1).ok_or("E_DEPTH")
}

impl Checker {
    fn visit(&mut self, e: &Expr, s: Scope<'_>, depth: u8) -> Checked<Ty> {
        self.left = self.left.checked_sub(1).ok_or("E_BUDGET")?;
        let ty = match e {
            Expr::Int(i) => Ty::Int(*i, *i),
            Expr::Bool(_) => Ty::Bool,
            Expr::Text(t) => {
                let n = u32::try_from(t.len()).map_err(|_| "E_SIZE")?;
                Ty::Text(n, n)
            }
            Expr::Path(p) => {
                if p.bytes().filter(|b| *b == b'.').count() > usize::from(depth) {
                    return Err("E_DEPTH");
                }
                resolve(p, s)?.clone()
            }
            Expr::List(items) => self.list(items, s, below(depth)?)?,
            Expr::Call(name, args) => self.call(name, args, s, below(depth)?)?,
        };
        types::validate(&ty)?;
        Ok(ty)
    }

    fn list(&mut self, items: &[Expr], s: Scope<'_>, depth: u8) -> Checked<Ty> {
        let (first, rest) = items.split_first().ok_or("E_AMBIGUOUS")?;
        let n = u32::try_from(items.len()).map_err(|_| "E_SIZE")?;
        let mut item = self.visit(first, s, depth)?;
        for e in rest {
            item = types::join(&item, &self.visit(e, s, depth)?)?;
        }
        Ok(Ty::List(Box::new(item), n, n))
    }

    fn call(&mut self, name: &str, args: &[Expr], s: Scope<'_>, d: u8) -> Checked<Ty> {
        match (name, args) {
            ("map" | "filter" | "all" | "exists" | "exists_one", [xs, body]) => {
                let list = self.visit(xs, s, d)?;
                self.collection(name, &list, body, s, below(d)?)
            }
            ("fold", [xs, seed, body]) => {
                let list = self.visit(xs, s, d)?;
                let init = self.visit(seed, s, d)?;
                self.fold(&list, &init, body, s, below(d)?)
            }
            (_, [x]) => ops::unary(name, &self.visit(x, s, d)?),
            (_, [x, y]) => ops::binary(name, &self.visit(x, s, d)?, &self.visit(y, s, d)?),
            ("ifelse", [test, t, f]) => {
                if self.visit(test, s, d)? != Ty::Bool {
                    return Err("E_TYPE");
                }
                types::join(&self.visit(t, s, d)?, &self.visit(f, s, d)?)
            }
            _ => Err("E_ARITY"),
        }
    }

    fn collection(
        &mut self,
        name: &str,
        list: &Ty,
        body: &Expr,
        s: Scope<'_>,
        d: u8,
    ) -> Checked<Ty> {
        let Ty::List(item, lo, hi) = list else {
            return Err("E_TYPE");
        };
        if s.item.is_some() {
            return Err("E_SHADOW");
        }
        let mut local = s;
        local.item = Some(item);
        let result = self.visit(body, local, d)?;
        match name {
            "map" => Ok(Ty::List(Box::new(result), *lo, *hi)),
            _ if result != Ty::Bool => Err("E_TYPE"),
            "filter" => Ok(Ty::List(item.clone(), 0, *hi)),
            _ => Ok(Ty::Bool),
        }
    }
}

fn check_root(path: &str) -> Checked<()> {
    if matches!(path, "v" | "c" | "ctx")
        || (path.starts_with("ctx.")
            && !matches!(
                path,
                "ctx.run.id" | "ctx.step.name" | "ctx.step.retry_count"
            ))
    {
        return Err("E_BINDING");
    }
    Ok(())
}
