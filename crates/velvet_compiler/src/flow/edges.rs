use super::*;

pub(super) fn initial(input: Ty, constants: Ty) -> Env {
    let run = Ty::Record(Env::from([("id".into(), Ty::Text(1, 64))]));
    let step = Ty::Record(Env::from([
        ("name".into(), Ty::Text(1, 64)),
        ("retry_count".into(), Ty::Int(0, i64::from(u32::MAX))),
    ]));
    let ctx = Ty::Record(Env::from([("run".into(), run), ("step".into(), step)]));
    Env::from([
        ("in".into(), input),
        ("v".into(), Ty::Record(Env::new())),
        ("c".into(), constants),
        ("ctx".into(), ctx),
    ])
}

type States<'s> = BTreeMap<&'s str, Env>;

fn absorb(dst: &mut Env, next: &Env) -> R<()> {
    need(dst.keys().eq(next.keys()), "E_JOIN")?;
    for (key, old) in dst.iter_mut() {
        *old = old.join(next.get(key).ok_or("E_JOIN")?)?;
    }
    Ok(())
}

fn merge<'a>(states: &mut States<'a>, key: &'a str, env: Env) -> R<()> {
    if let Some(old) = states.get_mut(key) {
        absorb(old, &env)?;
    } else {
        states.insert(key, env);
    }
    Ok(())
}

fn write(mut env: Env, assignments: &Env, cap: i64) -> R<Env> {
    let Some(Ty::Record(slots)) = env.get_mut("v") else {
        return Err("E_SLOT");
    };
    for (k, v) in assignments {
        need(
            !matches!(
                k.as_str(),
                "in" | "c" | "v" | "item" | "index" | "ctx" | "x" | "a" | "carry" | "res" | "err"
            ),
            "E_NAME",
        )?;
        need(slots.insert(k.clone(), v.clone()).is_none(), "E_SHADOW")?;
    }
    need(slots.len() <= 64, "E_LIMIT")?;
    env.get("v").ok_or("E_SLOT")?.fits(cap)?;
    env.remove("res");
    Ok(env)
}

impl<'s> Context<'s, '_> {
    pub(super) fn check_node(
        &mut self,
        n: &Node<'s>,
        env: Env,
        post: &Ty,
        states: &mut States<'s>,
    ) -> R<Local<'s>> {
        env.get("v").ok_or("E_SLOT")?.fits(self.program.cap)?;
        let mut local = Local::default();
        let mut success = env.clone();
        if let Some(result) = self.operation(n, &env, &mut local)? {
            result.fits(self.program.cap)?;
            success.insert("res".into(), result);
        }
        self.handlers(&n.handlers)?;
        self.visited.add(format!(
            "{} op {} {:?} {:?}",
            self.site, n.op, n.args, n.retry
        ))?;
        for (i, (_, _, target)) in n.handlers.iter().enumerate() {
            let mut failure = env.clone();
            failure.insert("err".into(), Ty::error());
            merge(states, target, failure)?;
            self.visited
                .add(format!("{} err {i} {target}", self.site))?;
        }
        let writes = self.routes(n, success, post, states)?;
        annotations::check(&annotations::parse(n.anns)?, &self.reads, &env, &writes)?;
        if n.op == "map" && n.args.first() == Some(&"child_run") {
            need(self.reads.is_empty(), "E_ISOLATION")?;
        }
        Ok(local)
    }

    fn operation(&mut self, n: &Node<'s>, env: &Env, local: &mut Local<'s>) -> R<Option<Ty>> {
        match n.op {
            "case" | "pass" | "return" | "fail" => Ok(None),
            "report" => {
                need(env.contains_key("err"), "E_HANDLER")?;
                let [alias, caps, to, arg] = n.args.as_slice() else {
                    return Err("E_REPORT");
                };
                let arg = self.eval(arg, env)?;
                let result = self.simple("report", alias, caps, to, &arg)?;
                need(result == Ty::Unit, "E_REPORT")?;
                local.metrics.sends = 1;
                Ok(None)
            }
            "wait" | "until" => {
                let [arg] = n.args.as_slice() else {
                    return Err("E_WAIT");
                };
                let delay = self.eval(arg, env)?;
                need(
                    match n.op {
                        "wait" => delay.subset(&Ty::Int(0, i64::from(u32::MAX))),
                        "until" => matches!(delay, Ty::Instant(..)),
                        _ => false,
                    },
                    "E_WAIT",
                )?;
                if let Ty::Int(_, hi) = delay {
                    local.metrics.delay_s = hi;
                } else {
                    self.proof.absolute_wait = true;
                }
                local.metrics.waits = 1;
                Ok(None)
            }
            "http" | "task" => self.action(n, env, local).map(Some),
            "observe" => self.observe(n, local).map(Some),
            "parallel" | "map" | "loop" => self.region(n, env, local).map(Some),
            _ => Err("E_OP"),
        }
    }

    fn routes(&mut self, n: &Node<'s>, mut env: Env, post: &Ty, states: &mut States<'s>) -> R<Env> {
        let mut merged = None;
        for (i, r) in n.routes.iter().enumerate() {
            let yes = if let Some(guard) = r.guard {
                need(self.eval(guard, &env)?.subset(&Ty::Bool), "E_GUARD")?;
                let yes = expr::refine(guard, &env, true)?;
                env = expr::refine(guard, &env, false)?;
                self.visited
                    .add(format!("{} guard {i} {:?}", self.site, r.guard))?;
                yes
            } else {
                env.clone()
            };
            match r.exit {
                Exit::Jump(t) => {
                    let mut assigns = Env::new();
                    for (name, e) in &r.updates {
                        assigns.insert((*name).into(), self.eval(e, &yes)?);
                        self.visited
                            .add(format!("{} write {i} {name}", self.site))?;
                    }
                    if let Some(old) = &mut merged {
                        absorb(old, &assigns)?;
                    } else {
                        merged = Some(assigns.clone());
                    }
                    merge(states, t, write(yes, &assigns, self.program.cap)?)?;
                    self.visited.add(format!("{} jump {i} {t}", self.site))?;
                }
                Exit::Return(expr) => {
                    self.returned(expr, &yes, post)?;
                    self.visited.add(format!("{} return {i}", self.site))?;
                }
                Exit::Fail(code, cause) => {
                    self.failure(code, cause, &yes)?;
                    self.visited.add(format!("{} fail {i}", self.site))?;
                }
            }
        }
        match merged {
            Some(m) => Ok(m),
            None => Ok(Env::new()),
        }
    }

    fn returned(&mut self, raw: &str, env: &Env, post: &Ty) -> R<()> {
        let result = self.eval(raw, env)?;
        need(result.subset(post), "E_POST")?;
        let bounds = match (&result, post) {
            (Ty::Int(a, b), Ty::Int(c, d))
            | (Ty::Text(a, b), Ty::Text(c, d))
            | (Ty::List(a, b, _), Ty::List(c, d, _))
            | (Ty::Bytes(a, b), Ty::Bytes(c, d))
            | (Ty::Instant(a, b), Ty::Instant(c, d)) => Some((*a, *b, *c, *d)),
            _ => None,
        };
        if let Some((a, b, c, d)) = bounds {
            let index = self.proof.count();
            let mut rows = vec![vec![b, -1]];
            if let Some(neg) = a.checked_neg() {
                rows.push(vec![neg, 1]);
            }
            let facts = rows.iter().map(Vec::as_slice).collect::<Vec<_>>();
            if let Some(lo) = c.checked_neg() {
                self.proof.goal("post.min", &facts, &[lo, 1])?;
            }
            self.proof.goal("post.max", &facts, &[d, -1])?;
            self.proof.post_at(index, (a, b, c, d))?;
        }
        Ok(())
    }
}
