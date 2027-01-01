use super::{Checked, Checker, Expr, Scope, Ty, below, ops, types::join};

impl<'a> Scope<'a> {
    fn with_acc(self, acc: &'a Ty) -> Self {
        Self {
            acc: Some(acc),
            ..self
        }
    }
}

impl Checker {
    pub(super) fn fold(
        &mut self,
        list: &Ty,
        init: &Ty,
        body: &Expr,
        s: Scope<'_>,
        d: u8,
    ) -> Checked<Ty> {
        let (local, n) = bind(s, list)?;
        if matches!(init, Ty::Int(..))
            && let Some(step) = self.delta(body, local, d)?
        {
            let prior = after(init, &step, 0, n.1.saturating_sub(1))?;
            let acc = local.with_acc(&prior);
            self.visit(body, acc, d)?;
            return after(init, &step, n.0, n.1);
        }
        let acc = local.with_acc(init);
        let output = self.visit(body, acc, d)?;
        if join(init, &output)? != *init {
            return Err("E_FOLD_INVARIANT");
        }
        Ok(init.clone())
    }

    // Prove body(a,x) ∈ a + step. The increment cannot read a. Check each
    // branch's predicate separately under the hull of all prior accumulators.
    fn delta(&mut self, expr: &Expr, scope: Scope<'_>, remaining: u8) -> Checked<Option<Ty>> {
        if accumulator(expr) {
            return Ok(Some(Ty::Int(0, 0)));
        }
        let Expr::Call(op, args) = expr else {
            return Ok(None);
        };
        let depth = below(remaining)?;
        let term = match (op.as_str(), args.as_slice()) {
            ("+", [a, t]) if accumulator(a) => self.visit(t, scope, depth)?,
            ("+", [t, a]) if accumulator(a) => self.visit(t, scope, depth)?,
            ("ifelse", [_, t, f]) => {
                let Some(a) = self.delta(t, scope, depth)? else {
                    return Ok(None);
                };
                let Some(b) = self.delta(f, scope, depth)? else {
                    return Ok(None);
                };
                join(&a, &b)?
            }
            _ => return Ok(None),
        };
        Ok(Some(term))
    }
}

fn accumulator(e: &Expr) -> bool {
    matches!(e,Expr::Path(p) if p=="a")
}

fn after(seed: &Ty, step: &Ty, lo: u32, hi: u32) -> Checked<Ty> {
    let count = Ty::Int(i64::from(lo), i64::from(hi));
    let increments = ops::binary("*", step, &count)?;
    ops::binary("+", seed, &increments)
}

fn bind<'a>(s: Scope<'a>, list: &'a Ty) -> Checked<(Scope<'a>, (u32, u32))> {
    let Ty::List(item, lo, hi) = list else {
        return Err("E_TYPE");
    };
    if s.item.is_some() || s.acc.is_some() {
        return Err("E_SHADOW");
    }
    Ok((
        Scope {
            item: Some(item),
            ..s
        },
        (*lo, *hi),
    ))
}
