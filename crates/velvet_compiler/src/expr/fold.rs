//! A fold first proves the domain of the seed and every possible body visit.
//! Summarize affine recurrences with an induction over the consumed suffix.
use super::{
    Check, Expr, Ty,
    checker::{Job, State},
    need, ops,
};

pub(super) enum Next<'a> {
    Begin(&'a Expr, &'a Expr),
    Delta(Ty, Ty, &'a Expr, Vec<bool>, bool),
    Affine(Ty),
    Stable(Ty, Ty, &'a Expr, bool),
    Position(&'a [Expr], &'a Expr),
    Visit(Ty, &'a [Expr], &'a Expr),
    Finish(Ty, &'a [Expr], &'a Expr),
}

pub(super) fn step<'a>(s: &mut State<'a, '_>, job: Next<'a>) -> Check<()> {
    match job {
        Next::Begin(source, body) => begin(s, source, body),
        Next::Delta(list, seed, body, signs, zero) => affine(s, list, seed, body, signs, zero),
        Next::Affine(result) => {
            unbind(s)?;
            s.pop()?.range()?;
            s.push(result)
        }
        Next::Stable(list, init, body, first) => stable(s, list, init, body, first),
        Next::Position(items, body) => {
            let prior = s.pop()?;
            let Some((x, rest)) = items.split_last() else {
                return s.push(prior);
            };
            s.work
                .extend([Job::Fold(Next::Visit(prior, rest, body)), Job::Eval(x)]);
            Ok(())
        }
        Next::Visit(prior, rest, body) => {
            let item = s.pop()?;
            bind(
                s,
                item,
                prior.clone(),
                body,
                Next::Finish(prior, rest, body),
            )
        }
        Next::Finish(prior, rest, body) => {
            unbind(s)?;
            let current = s.pop()?;
            prior.join(&current)?;
            s.push(current)?;
            s.work.push(Job::Fold(Next::Position(rest, body)));
            Ok(())
        }
    }
}

fn bind<'a>(s: &mut State<'a, '_>, item: Ty, acc: Ty, body: &'a Expr, next: Next<'a>) -> Check<()> {
    need(s.env.insert("x".into(), item).is_none(), "E_SHADOW")?;
    need(s.env.insert("a".into(), acc).is_none(), "E_SHADOW")?;
    s.work.extend([Job::Fold(next), Job::Eval(body)]);
    Ok(())
}

fn unbind(s: &mut State<'_, '_>) -> Check<()> {
    s.env.remove("x").ok_or("E_SCOPE")?;
    s.env.remove("a").ok_or("E_SCOPE")?;
    Ok(())
}

fn accumulator(e: &Expr) -> bool {
    matches!(e,Expr::Path(p) if p=="a")
}

fn terms(body: &Expr) -> Option<(Vec<(&Expr, bool)>, bool)> {
    let mut todo = vec![body];
    let mut terms = vec![];
    let mut zero = false;
    while let Some(node) = todo.pop() {
        if accumulator(node) {
            zero = true;
            continue;
        }
        let Expr::Call(op, args) = node else {
            return None;
        };
        match (op.as_str(), args.as_slice()) {
            ("+" | "-", [a, t]) if accumulator(a) => terms.push((t, op == "-")),
            ("+", [t, a]) if accumulator(a) => terms.push((t, false)),
            ("ifelse", [_, a, b]) => todo.extend([a, b]),
            _ => return None,
        }
    }
    Some((terms, zero))
}

fn begin<'a>(s: &mut State<'a, '_>, source: &'a Expr, body: &'a Expr) -> Check<()> {
    need(
        !s.env.contains_key("a") && !s.env.contains_key("x"),
        "E_SHADOW",
    )?;
    let seed = s.pop()?;
    let list = s.pop()?;
    let (_, n, item) = list.list()?;
    if matches!(seed, Ty::Int(..))
        && let Some((values, zero)) = terms(body)
    {
        s.env.insert("x".into(), item.clone());
        let signs = values.iter().map(|(_, sign)| *sign).collect();
        s.work
            .push(Job::Fold(Next::Delta(list, seed, body, signs, zero)));
        s.work
            .extend(values.into_iter().map(|(term, _)| Job::Eval(term)));
        return Ok(());
    }
    if let Expr::List(items) = source
        && (1..=16).contains(&items.len())
    {
        s.proof.rank("fold.position", n)?;
        s.push(seed)?;
        s.work.push(Job::Fold(Next::Position(items, body)));
        return Ok(());
    }
    bind(
        s,
        item.clone(),
        seed.clone(),
        body,
        Next::Stable(list, seed, body, true),
    )
}

fn stable<'a>(s: &mut State<'a, '_>, list: Ty, init: Ty, body: &'a Expr, first: bool) -> Check<()> {
    unbind(s)?;
    let step = s.pop()?;
    let (_, n, item) = list.list()?;
    let merged = init.join(&step)?;
    if n == 0 || step.subset(&init) {
        if n > 0 {
            s.proof.rank("fold.stable", n)?;
        }
        return s.push(init);
    }
    need(first, "E_FOLD_INVARIANT")?;
    bind(
        s,
        item.clone(),
        merged.clone(),
        body,
        Next::Stable(list, merged, body, false),
    )
}

fn affine<'a>(
    s: &mut State<'a, '_>,
    list: Ty,
    seed: Ty,
    body: &'a Expr,
    signs: Vec<bool>,
    zero: bool,
) -> Check<()> {
    let item = s.env.remove("x").ok_or("E_SCOPE")?;
    let mut step = zero.then_some(Ty::Int(0, 0));
    for minus in signs {
        let term = s.pop()?;
        let term = if minus {
            ops::unary("neg", &term)?
        } else {
            term
        };
        step = Some(if let Some(old) = step {
            old.join(&term)?
        } else {
            term
        });
    }
    let step = step.ok_or("E_FOLD")?;
    let (lo, hi, _) = list.list()?;
    let (l, h) = seed.range()?;
    let (d, e) = step.range()?;
    let before = Ty::Int(0, hi.checked_sub(1).ok_or("E_SIZE")?.max(0));
    let prior = ops::math("+", &seed, &ops::math("*", &step, &before)?)?;
    let result = ops::math("+", &seed, &ops::math("*", &step, &Ty::Int(lo, hi))?)?;
    s.proof.linear(hi, l, h, d, e)?;
    bind(s, item, prior, body, Next::Affine(result))
}
