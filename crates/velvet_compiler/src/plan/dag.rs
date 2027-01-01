use super::*;
fn scalar(ty: Ty, cost: Cost, inputs: &[&str]) -> Output {
    (
        ty,
        cost,
        ops::Meta::default(),
        inputs.iter().map(|s| (*s).to_owned()).collect(),
    )
}
fn cost(work: i64) -> Cost {
    Cost {
        work,
        lanes: 1,
        ..Cost::default()
    }
}
fn distinct(names: &[&str]) -> Check<i64> {
    need((2..=64).contains(&names.len()), "E_ARITY")?;
    let ns: BTreeSet<_> = names.iter().collect();
    need(ns.len() == names.len(), "E_DUPLICATE")?;
    i64::try_from(ns.len()).map_err(|_| "E_SIZE")
}
impl<'a> Plan<'a> {
    pub(super) fn apply(&mut self, id: &str, op: &str, args: &[&str]) -> Check<Output> {
        match (op, args) {
            ("calc", [name, raw]) => {
                let env = Env::from([("x".into(), self.value(name)?.clone())]);
                Ok(scalar(
                    expr::infer(raw, &env, self.cap, self.p)?,
                    cost(1),
                    &[name],
                ))
            }
            ("barrier", names) => {
                let n = distinct(names)?;
                let mut fields = Env::new();
                for name in names {
                    ident(name)?;
                    fields.insert((*name).into(), self.value(name)?.clone());
                }
                Ok(scalar(Ty::Record(fields), cost(sum(n, 1)?), names))
            }
            ("run", [arg, alias]) => self.run(id, arg, alias),
            ("publish", [arg, alias]) => self.publish(id, arg, alias),
            ("quorum", [k, names @ ..]) => self.join(op, number(k, 1, 64)?, names),
            ("first" | "any" | "priority" | "settle" | "all", names) => self.join(op, 1, names),
            _ => ops::apply(op, args, &self.types, &self.meta, self.cap, self.p),
        }
    }
    fn grant(&mut self, id: &str, alias: &str) -> Check<&'a Json> {
        ident(alias)?;
        let grant = self.grants.get(id).ok_or("E_GRANT")?;
        need(
            grant.key("alias")?.text()? == alias && self.used.insert(id.to_owned()),
            "E_GRANT",
        )?;
        Ok(grant)
    }
    fn claim(&mut self, domain: &str, write: bool) -> Check<()> {
        ident(domain)?;
        if let Some(old) = self.domains.insert(domain.into(), write) {
            need(crate::proof::policy::share(old, write), "E_INTERFERENCE")?;
        }
        Ok(())
    }
    fn run(&mut self, id: &str, arg: &str, alias: &str) -> Check<Output> {
        need(self.calls.len() < 64, "E_CHILDREN")?;
        let g = self.grant(id, alias)?;
        g.keys(&["alias", "flow", "domains"])?;
        let child = g.key("flow")?;
        let source = child.key("approved")?.text()?;
        crate::flow_host(child)?;
        let limit = child.key("limits")?.key("fuel")?.int()?;
        let start = self.p.fuel();
        need(limit > 0 && limit <= start, "E_CHILD_FUEL")?;
        let (seconds, _, _) = header(source.lines().next().ok_or("E_HEADER")?)?;
        need(seconds <= self.seconds, "E_DEADLINE")?;
        let mut nested = Proof::new(limit)?;
        nested.debit(source.len()).map_err(child_error)?;
        nested.debit(child.object_bytes()?).map_err(child_error)?;
        let (input, out, mut total) =
            flow::compile(source, child, &mut nested).map_err(child_error)?;
        self.p
            .import(nested, limit, source.len(), child.object_bytes()?)
            .map_err(child_error)?;
        need(self.value(arg)?.subset(&input), "E_INPUT")?;
        let wide = flow::concurrent(source)?;
        let domains = g.key("domains")?;
        let grants = child.key("grants")?.object()?;
        need(domains.object()?.len() == grants.len(), "E_DOMAINS")?;
        for (k, entry) in grants {
            let write = entry.key("mutates")?.boolean()?;
            need(!(wide && write), "E_MAP_WRITE")?;
            self.claim(domains.key(k)?.text()?, write)?;
        }
        self.calls.insert(id.into());
        total.work = sum(total.work, 1)?;
        Ok(scalar(
            Ty::Result(Box::new(out), Box::new(Ty::error())),
            total,
            &[arg],
        ))
    }
    fn publish(&mut self, id: &str, arg: &str, alias: &str) -> Check<Output> {
        need(
            self.meta.get(arg).is_some_and(|m| m.compacted),
            "E_COMPACTION",
        )?;
        let g = self.grant(id, alias)?;
        g.keys(&[
            "alias", "domain", "snapshot", "atomic", "dedup", "fence", "retain",
        ])?;
        for k in ["atomic", "dedup", "fence", "retain"] {
            need(g.key(k)?.boolean()?, "E_PUBLICATION")?;
        }
        ident(g.key("snapshot")?.text()?)?;
        self.claim(g.key("domain")?.text()?, true)?;
        let n = self.value(arg)?.list()?.1;
        let result = Ty::Result(Box::new(Ty::Unit), Box::new(Ty::error()));
        Ok(scalar(
            result,
            Cost {
                sends: 1,
                ..cost(sum(n, 2)?)
            },
            &[arg],
        ))
    }
    fn join(&mut self, op: &str, k: i64, names: &[&str]) -> Check<Output> {
        let n = distinct(names)?;
        let k = if matches!(op, "all" | "settle") { n } else { k };
        need(
            crate::proof::policy::quorum(k, n) && names.iter().all(|s| self.calls.contains(*s)),
            "E_JOIN",
        )?;
        let (first, rest) = names.split_first().ok_or("E_JOIN")?;
        let mut ty = self.value(first)?.clone();
        for operand in rest {
            ty = ty.join(self.value(operand)?)?;
        }
        let result = match (op, ty) {
            ("settle", t) => Ty::List(n, n, Box::new(t)),
            ("all" | "quorum", Ty::Result(ok, err)) => {
                Ty::Result(Box::new(Ty::List(k, k, ok)), err)
            }
            (_, t) => t,
        };
        thresholds(self.p, n, k)?;
        let work = sum(1, n.checked_mul(3).ok_or("E_SIZE")?)?;
        let space = n.checked_mul(32).ok_or("E_SIZE")?;
        Ok(scalar(
            result,
            Cost {
                space,
                ..cost(work)
            },
            names,
        ))
    }
}

fn thresholds(p: &mut Proof, n: i64, k: i64) -> Check<()> {
    let left = n.checked_sub(k).ok_or("E_RANGE")?;
    let mut rows: Vec<&[i64]> = vec![&[0, 1, 0, 0], &[0, 0, 1, 0], &[0, 0, 0, 1]];
    let upper = [n, -1, -1, -1];
    let lower = [n.checked_neg().ok_or("E_RANGE")?, 1, 1, 1];
    let ready = [k.checked_neg().ok_or("E_RANGE")?, 1, 0, 0];
    let fail = [
        left.checked_neg()
            .and_then(|x| x.checked_sub(1))
            .ok_or("E_RANGE")?,
        0,
        1,
        0,
    ];
    rows.extend([upper.as_slice(), lower.as_slice(), ready.as_slice()]);
    p.goal("quorum", &rows, &[left, 0, 0, -1])?;
    rows.pop();
    rows.push(&fail);
    p.goal(
        "impossible",
        &rows,
        &[k.checked_sub(1).ok_or("E_RANGE")?, -1, 0, -1],
    )?;
    p.rank("drain", n)
}
fn child_error(err: &'static str) -> &'static str {
    if err == "E_FUEL" { "E_CHILD_FUEL" } else { err }
}
