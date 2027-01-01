//! Bounded expression syntax. Pending work lives on an explicit stack, never the call stack.
use super::Expr;
use super::{lex, tree};

pub(super) type Check<T> = Result<T, &'static str>;
pub(super) const SYNTAX: &str = "E_SYNTAX";
pub(super) const LIMIT: &str = "E_LIMIT";
const ROOTS: [&str; 11] = [
    "in", "v", "c", "res", "err", "ctx", "item", "index", "carry", "x", "a",
];

enum Job<'a> {
    Start(u8),
    Tail(u8, bool),
    Atom,
    Receiver,
    Close(&'static str),
    Finish(&'a str, usize),
    Args(&'a str, usize),
    Else,
    Pipe,
    Record(Vec<String>),
}

struct Parser<'a> {
    tokens: std::vec::IntoIter<&'a str>,
    jobs: Vec<Job<'a>>,
    values: Vec<tree::Node>,
}

pub(super) fn parse(source: &str) -> Result<Expr, &'static str> {
    let mut parser = Parser {
        tokens: lex::tokens(source)?.into_iter(),
        jobs: vec![Job::Start(0)],
        values: Vec::new(),
    };
    for _ in 0..65536 {
        let Some(job) = parser.jobs.pop() else { break };
        parser.step(job)?;
    }
    if !parser.jobs.is_empty() || parser.tokens.len() != 0 || parser.values.len() != 1 {
        return Err(SYNTAX);
    }
    Ok(parser.values.pop().ok_or(SYNTAX)?.expr)
}

impl<'a> Parser<'a> {
    fn step(&mut self, job: Job<'a>) -> Check<()> {
        match job {
            Job::Pipe => self.pipe(),
            Job::Record(keys) => self.record(keys),
            Job::Start(power) => self.start(power),
            Job::Tail(power, compared) => self.tail(power, compared),
            Job::Atom => self.atom(),
            Job::Receiver => self.receiver(),
            Job::Close(end) => self.expect(end),
            Job::Finish(op, n) => tree::finish(&mut self.values, op, n),
            Job::Args(name, n) => self.args(name, n),
            Job::Else => {
                self.expect(":")?;
                self.jobs.extend([Job::Finish("ifelse", 3), Job::Start(1)]);
                Ok(())
            }
        }
    }

    fn peek(&self) -> Option<&'a str> {
        self.tokens.as_slice().first().copied()
    }

    fn take(&mut self) -> Check<&'a str> {
        self.tokens.next().ok_or(SYNTAX)
    }

    fn expect(&mut self, token: &str) -> Check<()> {
        if self.take()? == token {
            Ok(())
        } else {
            Err(SYNTAX)
        }
    }

    fn start(&mut self, power: u8) -> Check<()> {
        if power == 0 {
            self.jobs.push(Job::Pipe);
        }
        self.jobs.push(Job::Tail(power, false));
        if let Some(token @ ("!" | "-")) = self.peek() {
            self.expect(token)?;
            if token == "-" && self.peek() == Some("9223372036854775808") {
                self.expect("9223372036854775808")?;
                self.values.push(tree::literal(Expr::Int(i64::MIN)));
            } else {
                let name = if token == "-" { "neg" } else { "!" };
                self.jobs.extend([Job::Finish(name, 1), Job::Start(7)]);
            }
        } else {
            self.jobs.extend([Job::Receiver, Job::Atom]);
        }
        Ok(())
    }

    fn tail(&mut self, power: u8, compared: bool) -> Check<()> {
        let Some(op) = self.peek() else {
            return Ok(());
        };
        let Some(rank) = precedence(op) else {
            return Ok(());
        };
        if rank < power {
            return Ok(());
        }
        self.expect(op)?;
        if rank == 1 {
            self.jobs.extend([Job::Else, Job::Start(1)]);
        } else if rank == 4 && compared {
            return Err(SYNTAX);
        } else {
            self.jobs.extend([
                Job::Tail(power, rank == 4),
                Job::Finish(op, 2),
                Job::Start(rank.checked_add(1).ok_or(LIMIT)?),
            ]);
        }
        Ok(())
    }

    fn atom(&mut self) -> Check<()> {
        let token = self.take()?;
        match token {
            "(" => self.jobs.extend([Job::Close(")"), Job::Start(0)]),
            "[" => self.begin_args("[]")?,
            "{" => self.record(Vec::new())?,
            "unit" => self.values.push(tree::literal(Expr::Unit)),
            "null" => self.values.push(tree::literal(Expr::Null)),
            "true" | "false" => self.values.push(tree::literal(Expr::Bool(token == "true"))),
            x if ROOTS.contains(&x) => self.path(x)?,
            x if x.starts_with('"') => {
                self.values
                    .push(tree::literal(Expr::Text(lex::unquote(x)?)));
            }
            x if x.contains('.') && x.parse::<f64>().is_ok_and(f64::is_finite) => {
                self.values.push(tree::literal(Expr::Float(x.to_owned())));
            }
            x if x.as_bytes().first().is_some_and(u8::is_ascii_digit) => {
                let value = x.parse::<i64>().map_err(|_| "E_OVERFLOW")?;
                self.values.push(tree::literal(Expr::Int(value)));
            }
            x if tree::arity(x).is_some() || x == "tuple" => {
                self.expect("(")?;
                self.begin_args(x)?;
            }
            _ => return Err(SYNTAX),
        }
        Ok(())
    }

    fn path(&mut self, root: &str) -> Check<()> {
        let mut value = root.to_owned();
        let mut height = 0_u8;
        while self.peek() == Some(".") {
            self.expect(".")?;
            let field = self.take()?;
            if !field.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                || matches!(field, "true" | "false" | "null" | "unit")
            {
                return Err(SYNTAX);
            }
            height = height.checked_add(1).ok_or(LIMIT)?;
            if height > 10 {
                return Err(LIMIT);
            }
            value.push('.');
            value.push_str(field);
        }
        self.values.push(tree::Node {
            expr: Expr::Path(value),
            height,
        });
        Ok(())
    }

    fn begin_args(&mut self, name: &'a str) -> Check<()> {
        if name == "none" {
            self.expect(")")?;
            self.jobs.push(Job::Finish("none", 0));
            return Ok(());
        }
        if name == "[]" && self.peek() == Some("]") {
            self.expect("]")?;
            self.jobs.push(Job::Finish("[]", 0));
        } else {
            self.jobs.extend([Job::Args(name, 1), Job::Start(0)]);
        }
        Ok(())
    }

    fn args(&mut self, name: &'a str, n: usize) -> Check<()> {
        let end = if name == "[]" { "]" } else { ")" };
        if self.peek() == Some(",") {
            self.expect(",")?;
            self.jobs.extend([
                Job::Args(name, n.checked_add(1).ok_or(LIMIT)?),
                Job::Start(0),
            ]);
        } else {
            self.expect(end)?;
            if !matches!(name, "[]" | "tuple") && tree::arity(name) != Some(n) {
                return Err("E_ARITY");
            }
            self.jobs.push(Job::Finish(name, n));
        }
        Ok(())
    }

    fn pipe(&mut self) -> Check<()> {
        if self.peek() != Some("|>") {
            return Ok(());
        }
        self.expect("|>")?;
        let op = self.take()?;
        self.expect("(")?;
        self.jobs.push(Job::Pipe);
        match op {
            "size" => {
                self.expect(")")?;
                self.jobs.push(Job::Finish("len", 1));
            }
            "map" | "filter" | "all" | "exists" | "exists_one" => {
                self.jobs
                    .extend([Job::Finish(op, 2), Job::Close(")"), Job::Start(0)])
            }
            "fold" => self.jobs.extend([Job::Args("fold", 2), Job::Start(0)]),
            _ => return Err(SYNTAX),
        }
        Ok(())
    }

    fn record(&mut self, mut keys: Vec<String>) -> Check<()> {
        if self.peek() == Some("}") {
            self.expect("}")?;
            tree::finish(&mut self.values, "{}", keys.len())?;
            let node = self.values.last_mut().ok_or(SYNTAX)?;
            let Expr::Call(name, _) = &mut node.expr else {
                return Err(SYNTAX);
            };
            *name = format!("{{{}}}", keys.join(","));
            return Ok(());
        }
        if !keys.is_empty() {
            self.expect(",")?;
        }
        let key = self.take()?;
        crate::ident(key)?;
        if keys.len() >= 64 || keys.last().is_some_and(|v| v.as_str() >= key) {
            return Err("E_FIELD");
        }
        keys.push(key.to_owned());
        self.expect("=")?;
        self.jobs.extend([Job::Record(keys), Job::Start(0)]);
        Ok(())
    }

    fn receiver(&mut self) -> Check<()> {
        let Some(token) = self.peek().filter(|s| s.starts_with('.') && *s != ".") else {
            return Ok(());
        };
        self.expect(token)?;
        self.jobs.push(Job::Receiver);
        if token == ".size()" {
            self.jobs.push(Job::Finish("len", 1));
            return Ok(());
        }
        let name = token
            .strip_prefix('.')
            .and_then(|s| s.strip_suffix('('))
            .ok_or(SYNTAX)?;
        self.expect("x")?;
        self.expect(",")?;
        self.jobs
            .extend([Job::Finish(name, 2), Job::Close(")"), Job::Start(0)]);
        Ok(())
    }
}

pub(super) fn precedence(op: &str) -> Option<u8> {
    match op {
        "?" => Some(1),
        "||" => Some(2),
        "&&" => Some(3),
        "==" | "!=" | "<" | ">" | "<=" | ">=" => Some(4),
        "+" | "-" => Some(5),
        "*" | "/" | "%" => Some(6),
        _ => None,
    }
}
