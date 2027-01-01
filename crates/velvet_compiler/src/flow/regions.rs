use super::*;

fn list(lo: i64, hi: i64, item: Ty) -> Ty {
    Ty::List(lo, hi, Box::new(item))
}

fn counter(path: &str, seed: &Ty, rhs: &str, n: i64, p: &mut Proof) -> R<Option<Ty>> {
    let Ty::Int(lo, hi) = *seed else {
        return Ok(None);
    };
    let Some(suffix) = rhs.strip_prefix(path) else {
        return Ok(None);
    };
    if !suffix.starts_with(['+', '-']) {
        return Ok(None);
    }
    let Ok(delta) = suffix.parse::<i64>() else {
        return Ok(None);
    };
    let shift = n
        .checked_sub(1)
        .and_then(|v| v.checked_mul(delta))
        .ok_or("E_OVERFLOW")?;
    p.linear(n, lo, hi, delta, delta)?;
    let a = lo.checked_add(shift.min(0)).ok_or("E_OVERFLOW")?;
    let b = hi.checked_add(shift.max(0)).ok_or("E_OVERFLOW")?;
    Ok(Some(Ty::Int(a, b)))
}

fn head(g: &Graph<'_>, seed: &Ty, mut grant: Ty, n: i64, p: &mut Proof) -> R<Ty> {
    if g.nodes.len() != 1 {
        return Ok(grant);
    }
    let step = g.nodes.get(g.start).ok_or("E_START")?;
    if step.op != "return" {
        return Ok(grant);
    }
    let [
        Route {
            exit: Exit::Return(expr),
            ..
        },
    ] = step.routes.as_slice()
    else {
        return Err("E_EXIT");
    };
    if let Some(t) = counter("in", seed, expr, n, p)? {
        return Ok(t);
    }
    if let Ty::Record(fields) = &mut grant
        && expr.starts_with('{')
        && expr.ends_with('}')
    {
        for (k, e) in bindings(wrap(expr, '{', '}')?)? {
            if let Some(t) = counter(&format!("in.{k}"), seed.field(k)?, e, n, p)? {
                fields.insert(k.to_string(), t);
            }
        }
    }
    Ok(grant)
}

impl<'s> Context<'s, '_> {
    pub(super) fn region(&mut self, n: &Node<'s>, env: &Env, c: &mut Local<'s>) -> R<Ty> {
        match n.op {
            "loop" => self.repeated(&n.args, env, c),
            "parallel" => self.parallel(&n.args, env, c),
            "map" => self.mapped(&n.args, env, c),
            _ => Err("E_REGION"),
        }
    }

    fn parallel(&mut self, args: &[&'s str], env: &Env, c: &mut Local<'s>) -> R<Ty> {
        need((2..=64).contains(&args.len()), "E_BRANCH")?;
        let mut labels = BTreeSet::new();
        let mut out: Option<Ty> = None;
        for pair in args {
            let (label, raw) = pair.split_once('=').ok_or("E_BRANCH")?;
            need(labels.insert(id(label)?), "E_DUPLICATE")?;
            let (child, vals) = call(raw)?;
            let [value] = vals.as_slice() else {
                return Err("E_BRANCH");
            };
            let arg = self.eval(value, env)?;
            let t = self.enqueue(child, arg)?;
            c.children.push(child);
            out = Some(match out {
                Some(old) => old.join(&t)?,
                None => t,
            });
        }
        let k = i64::try_from(args.len()).map_err(|_| "E_LIMIT")?;
        c.metrics.branches = k;
        c.metrics.slots = k;
        c.times = 1;
        c.concurrency = 1;
        counts::window(k, self.proof)?;
        Ok(list(k, k, out.ok_or("E_BRANCH")?))
    }

    fn repeated(&mut self, args: &[&'s str], env: &Env, c: &mut Local<'s>) -> R<Ty> {
        let [count, raw, child, guard, mode] = args else {
            return Err("E_LOOP");
        };
        let n = pos(count)?;
        need(n <= self.limit("max_loop")?, "E_LOOP")?;
        match *mode {
            "return" => {
                self.exhausted.insert(self.site.clone());
            }
            "fail" => {}
            _ => return Err("E_EXHAUST"),
        }
        let seed = self.eval(raw, env)?;
        let g = self.program.graph(child)?;
        let grant = self.ty(g.arg)?;
        need(g.arg == g.post && seed.subset(&grant), "E_CARRY")?;
        self.proof.rank("loop", n)?;
        crate::induction::counter(n, self.proof)?;
        let arg = head(g, &seed, grant, n, self.proof)?;
        let result = self.enqueue(child, arg)?;
        let mut check = env.clone();
        check.insert("carry".into(), result.clone());
        need(self.eval(guard, &check)?.subset(&Ty::Bool), "E_TEST")?;
        c.metrics.loops = n;
        c.times = n;
        c.concurrency = 1;
        c.children.push(child);
        Ok(result)
    }

    fn source(&mut self, raw: &str, mode: &str, env: &Env, m: &mut Metrics) -> R<Ty> {
        let (op, args) = call(raw)?;
        match (op, args.as_slice()) {
            ("items", [e]) if mode == "lane" => self.eval(e, env),
            ("source", [name, permissions, to, e]) => {
                let arg = self.eval(e, env)?;
                m.sends = 1;
                self.simple("reader", name, permissions, to, &arg)
            }
            _ => Err("E_SOURCE"),
        }
    }

    fn batch(&mut self, raw: &str, env: &Env, item: Ty, n: i64) -> R<Ty> {
        if raw == "none" {
            return Ok(item);
        }
        let ("batch", args) = call(raw)? else {
            return Err("E_BATCH");
        };
        let [count, size, init] = args.as_slice() else {
            return Err("E_BATCH");
        };
        let fixed = self.eval(init, env)?;
        let packet = |k| {
            Ty::Record(Env::from([
                ("input".into(), fixed.clone()),
                ("items".into(), list(1, k, item.clone())),
            ]))
        };
        need(packet(1).size()? <= pos(size)?, "E_BATCH_BYTES")?;
        Ok(packet(pos(count)?.min(n.max(1))))
    }

    fn mapped(&mut self, args: &[&'s str], env: &Env, c: &mut Local<'s>) -> R<Ty> {
        let [
            mode,
            label,
            max,
            conc,
            count,
            pct,
            source,
            selector,
            batch,
            child,
            sink,
        ] = args
        else {
            return Err("E_MAP");
        };
        need(
            matches!(*mode, "lane" | "child_run") && self.labels.insert(id(label)?),
            "E_LABEL",
        )?;
        need(*mode != "child_run" || label.len() <= 40, "E_LABEL")?;
        let (n, width, fail, percent) = (pos(max)?, pos(conc)?, num(count)?, num(pct)?);
        need(
            n <= 1_000_000 && width <= n.min(10_000) && fail <= n && percent <= 100,
            "E_MAP",
        )?;
        c.times = n;
        c.concurrency = width;
        c.children.push(child);
        let m = &mut c.metrics;
        m.processors = n;
        m.reads = n;
        m.slots = width;
        counts::window(width, self.proof)?;
        let items = self.source(source, mode, env, m)?;
        let (lo, hi, item) = items.list()?;
        need(hi <= n, "E_ITEMS")?;
        self.proof.goal("items", &[&[hi, -1], &[0, 1]], &[n, -1])?;
        let mut local = env.clone();
        local.insert("item".into(), item.clone());
        local.insert(
            "index".into(),
            Ty::Int(0, hi.checked_sub(1).ok_or("E_RANGE")?.max(0)),
        );
        let selected = self.eval(selector, &local)?;
        let packet = self.batch(batch, env, selected, hi)?;
        let mut out = self.enqueue(child, packet)?;
        if fail > 0 || percent > 0 {
            out = Ty::Result(Box::new(out), Box::new(Ty::error()));
        }
        self.publish(batch, sink, m, lo, hi, out)
    }

    fn publish(
        &mut self,
        batch: &str,
        sink: &str,
        m: &mut Metrics,
        lo: i64,
        hi: i64,
        out: Ty,
    ) -> R<Ty> {
        let n = m.processors;
        let lower = if batch == "none" {
            lo
        } else {
            m.checks = counts::product(2, n, self.proof)?;
            i64::from(lo > 0)
        };
        let result = list(lower, hi, out);
        if sink == "collect" {
            return Ok(result);
        }
        let ("sink", params) = call(sink)? else {
            return Err("E_SINK");
        };
        let [name, perms, to] = params.as_slice() else {
            return Err("E_SINK");
        };
        m.sends = counts::add(m.sends, counts::add(n, 1)?)?;
        self.simple("writer", name, perms, to, &result)
    }
}
