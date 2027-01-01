use super::construct::{Out, build};
use super::{Check, Env, Expr, Proof, Ty, fold, need, ops, path};

pub(super) enum Job<'a> {
    Eval(&'a Expr),
    Apply(&'a str, &'a [Expr]),
    Bind(&'a str, &'a Expr, &'a Expr),
    Collection(&'a str, Ty),
    Local(Ty, &'a Expr),
    Unbind,
    Merge,
    Fold(fold::Next<'a>),
}

pub(super) struct State<'a, 'p> {
    pub(super) work: Vec<Job<'a>>,
    stack: Vec<Out>,
    pub(super) env: Env,
    pub(super) proof: &'p mut Proof,
    cap: i64,
    left: usize,
}

pub(super) fn analyze(root: &Expr, env: &Env, cap: i64, proof: &mut Proof) -> Check<Ty> {
    let mut s = State {
        work: vec![Job::Eval(root)],
        stack: Vec::new(),
        env: env.clone(),
        proof,
        cap,
        left: 262144,
    };
    for _ in 0..65536 {
        let Some(job) = s.work.pop() else {
            need(s.stack.len() == 1, "E_ARITY")?;
            return s.pop();
        };
        need(s.stack.len() <= 4096 && s.work.len() <= 8192, "E_BUDGET")?;
        s.step(job)?;
    }
    Err("E_BUDGET")
}

impl<'a> State<'a, '_> {
    pub(super) fn pop(&mut self) -> Check<Ty> {
        self.stack.pop().ok_or("E_ARITY")?.complete()
    }
    pub(super) fn push(&mut self, t: Ty) -> Check<()> {
        self.save(Out::Ready(t))
    }
    fn save(&mut self, t: Out) -> Check<()> {
        let before = self.left;
        t.fit(self.cap, &mut self.left)?;
        self.proof
            .debit(before.checked_sub(self.left).ok_or("E_BUDGET")?)?;
        self.stack.push(t);
        Ok(())
    }
    fn step(&mut self, job: Job<'a>) -> Check<()> {
        use Job::{Apply, Bind, Collection, Eval, Fold, Local, Merge, Unbind};
        match job {
            Eval(node) => self.eval(node),
            Apply(op, args) => {
                let base = self.stack.len().checked_sub(args.len()).ok_or("E_ARITY")?;
                let values = self.stack.split_off(base);
                let result = build(op, args, values, self.proof)?;
                self.save(result)
            }
            Bind(op, a, b) => self.bind(op, a, b),
            Collection(op, list) => {
                let item = self.pop()?;
                let Ty::List(l, h, t) = list else {
                    return Err("E_LIST");
                };
                match op {
                    "map" => self.push(Ty::List(l, h, Box::new(item))),
                    _ if !ops::boolean(&item) => Err("E_TYPE"),
                    "filter" => self.push(Ty::List(0, h, t)),
                    _ => self.push(Ty::Bool),
                }
            }
            Local(item, e) => {
                need(self.env.insert("x".into(), item).is_none(), "E_SHADOW")?;
                self.work.extend([Unbind, Eval(e)]);
                Ok(())
            }
            Unbind => {
                self.env.remove("x").ok_or("E_BINDING")?;
                Ok(())
            }
            Merge => {
                let b = self.pop()?;
                let a = self.pop()?;
                self.push(a.join(&b)?)
            }
            Fold(next) => fold::step(self, next),
        }
    }

    fn eval(&mut self, node: &'a Expr) -> Check<()> {
        match node {
            Expr::Int(i) => self.push(Ty::Int(*i, *i)),
            Expr::Bool(b) => self.push(Ty::Exact(*b)),
            Expr::Unit => self.push(Ty::Unit),
            Expr::Null => self.push(Ty::Null),
            Expr::Float(_) => self.push(Ty::Float),
            Expr::Text(s) => self.push(Ty::Labels(vec![s.clone()])),
            Expr::Path(s) => self.push(path(s, &self.env)?.clone()),
            Expr::List(xs) => self.schedule("[]", xs),
            Expr::Call(name, args) => self.schedule(name, args),
        }
    }

    fn schedule(&mut self, op: &'a str, args: &'a [Expr]) -> Check<()> {
        use Job::{Apply, Bind, Eval, Fold};
        match (op, args) {
            ("map" | "filter" | "exists" | "exists_one" | "all", [xs, body]) => {
                self.work.extend([Bind(op, body, body), Eval(xs)]);
            }
            ("match_option" | "match_result", [arg, a, b]) => {
                self.work.extend([Bind(op, a, b), Eval(arg)]);
            }
            ("fold", [xs, seed, body]) => {
                self.work
                    .extend([Fold(fold::Next::Begin(xs, body)), Eval(seed), Eval(xs)]);
            }
            _ => {
                need(!op.starts_with('{') || args.len() <= 64, "E_FIELDS")?;
                self.work.push(Apply(op, args));
                self.work.extend(args.iter().rev().map(Eval));
            }
        }
        Ok(())
    }

    fn bind(&mut self, op: &'a str, a: &'a Expr, b: &'a Expr) -> Check<()> {
        use Job::{Collection, Eval, Local, Merge};
        need(!self.env.contains_key("x"), "E_SHADOW")?;
        match (op, self.pop()?) {
            ("match_option", Ty::Option(x)) => self.work.extend([Merge, Local(*x, b), Eval(a)]),
            ("match_result", Ty::Result(x, y)) => {
                self.work.extend([Merge, Local(*y, b), Local(*x, a)])
            }
            ("match_option" | "match_result", _) => return Err("E_TYPE"),
            (_, t) => {
                let item = t.list()?.2.clone();
                self.work.extend([Collection(op, t), Local(item, a)]);
            }
        }
        Ok(())
    }
}
