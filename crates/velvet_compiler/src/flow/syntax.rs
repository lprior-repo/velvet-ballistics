use super::*;

pub(super) type Pairs<'a> = Vec<(&'a str, &'a str)>;

pub(super) fn id(s: &str) -> R<&str> {
    crate::ident(s)?;
    Ok(s)
}

pub(super) fn num(s: &str) -> R<i64> {
    let n = s.parse::<u32>().map_err(|_| "E_NUMBER")?;
    need(n.to_string() == s, "E_NUMBER")?;
    Ok(n.into())
}
pub(super) fn pos(s: &str) -> R<i64> {
    let n = num(s)?;
    need(n > 0, "E_POSITIVE")?;
    Ok(n)
}
pub(super) fn sec(s: &str) -> R<i64> {
    pos(s.strip_suffix('s').ok_or("E_DURATION")?)
}

pub(super) fn wrap(s: &str, a: char, b: char) -> R<&str> {
    s.strip_prefix(a)
        .and_then(|v| v.strip_suffix(b))
        .ok_or("E_DELIMITER")
}

pub(super) fn fields(s: &str) -> R<Vec<&str>> {
    if s.is_empty() {
        return Ok(Vec::new());
    }
    split(s, ",", 64)
}

#[derive(Default)]
struct Lex {
    quote: bool,
    escape: bool,
    stack: Vec<char>,
}
impl Lex {
    fn outer(&mut self, c: char) -> R<bool> {
        if self.quote {
            if self.escape {
                self.escape = false;
            } else if c == '\\' {
                self.escape = true;
            } else if c == '"' {
                self.quote = false;
            }
            return Ok(false);
        }
        need(self.stack.len() <= 32, "E_DEPTH")?;
        match c {
            '"' => self.quote = true,
            '(' => self.stack.push(')'),
            '[' => self.stack.push(']'),
            '{' => self.stack.push('}'),
            ')' | ']' | '}' => need(self.stack.pop() == Some(c), "E_DELIMITER")?,
            _ => return Ok(self.stack.is_empty()),
        }
        Ok(false)
    }
}

pub(super) fn split<'a>(s: &'a str, sep: &str, limit: usize) -> R<Vec<&'a str>> {
    let mut lex = Lex::default();
    let mut start = 0;
    let mut out = Vec::new();
    for (i, c) in s.char_indices() {
        if i < start || !lex.outer(c)? {
            continue;
        }
        if s.get(i..).is_some_and(|x| x.starts_with(sep)) {
            need(i > start && out.len() < limit, "E_ARITY")?;
            out.push(s.get(start..i).ok_or("E_RANGE")?);
            start = i.checked_add(sep.len()).ok_or("E_RANGE")?;
        }
    }
    need(
        lex.stack.is_empty() && !lex.quote && start < s.len() && out.len() < limit,
        "E_DELIMITER",
    )?;
    out.push(s.get(start..).ok_or("E_RANGE")?);
    Ok(out)
}

pub(super) fn call(s: &str) -> R<(&str, Vec<&str>)> {
    let (op, args) = s.split_once('(').ok_or("E_CALL")?;
    Ok((id(op)?, fields(args.strip_suffix(')').ok_or("E_CALL")?)?))
}

pub(super) fn bindings(s: &str) -> R<Pairs<'_>> {
    let mut prev = "";
    let mut out = Vec::new();
    for f in fields(s)? {
        let (name, value) = f.split_once('=').ok_or("E_BIND")?;
        need(id(name)? > prev && !value.is_empty(), "E_ORDER")?;
        out.push((name, value));
        prev = name;
    }
    Ok(out)
}

pub(super) enum Exit<'a> {
    Jump(&'a str),
    Return(&'a str),
    Fail(&'a str, &'a str),
}
pub(super) struct Route<'a> {
    pub guard: Option<&'a str>,
    pub updates: Pairs<'a>,
    pub exit: Exit<'a>,
}

impl<'a> Route<'a> {
    pub(super) fn parse(s: &'a str) -> R<Self> {
        let mut updates = Vec::new();
        let exit = if let Some(e) = s.strip_prefix("return ") {
            Exit::Return(e)
        } else if let Some(t) = s.strip_prefix("-> ") {
            Exit::Jump(id(t)?)
        } else if let Some(b) = s.strip_prefix("let ") {
            let (u, t) = b.rsplit_once(" -> ").ok_or("E_JUMP")?;
            updates = bindings(u)?;
            need(!updates.is_empty(), "E_BIND")?;
            Exit::Jump(id(t)?)
        } else {
            let ("fail", args) = call(s)? else {
                return Err("E_ROUTE");
            };
            let [code, cause] = args.as_slice() else {
                return Err("E_FAIL");
            };
            Exit::Fail(code, cause)
        };
        Ok(Self {
            guard: None,
            updates,
            exit,
        })
    }
}

fn arm(s: &str) -> R<Route<'_>> {
    let parts = split(s, "=>", 2)?;
    let [guard, route] = parts.as_slice() else {
        return Err("E_ARM");
    };
    let mut r = Route::parse(route)?;
    if *guard != "_" {
        r.guard = Some(guard);
    }
    Ok(r)
}

fn choices(s: &str) -> R<Vec<Route<'_>>> {
    let src = wrap(s, '{', '}')?;
    let mut out = Vec::new();
    let mut start = 0;
    let mut lex = Lex::default();
    let mut binding = false;
    for (i, c) in src.char_indices() {
        if !lex.outer(c)? {
            continue;
        }
        let rest = src.get(i..).ok_or("E_RANGE")?;
        if rest.starts_with("=>let ") {
            binding = true;
        }
        if rest.starts_with(" -> ") {
            binding = false;
        }
        if c == ',' && !binding {
            let r = arm(src.get(start..i).ok_or("E_RANGE")?)?;
            need(r.guard.is_some() && out.len() < 64, "E_ARM")?;
            out.push(r);
            start = i.checked_add(1).ok_or("E_RANGE")?;
        }
    }
    let last = arm(src.get(start..).ok_or("E_ARM")?)?;
    need(last.guard.is_none() && !out.is_empty(), "E_ELSE")?;
    out.push(last);
    Ok(out)
}

pub(super) struct Node<'a> {
    pub anns: &'a str,
    pub op: &'a str,
    pub args: Vec<&'a str>,
    pub routes: Vec<Route<'a>>,
    pub handlers: Vec<(&'a str, &'a str, &'a str)>,
    pub retry: Vec<&'a str>,
}

impl<'a> Node<'a> {
    pub(super) fn parse(s: &'a str) -> R<(&'a str, Self)> {
        let (hdr, body) = s.split_once(": ").ok_or("E_NODE")?;
        let (name, anns) = match hdr.split_once('[') {
            Some((name, rest)) => {
                let a = rest.strip_suffix(']').ok_or("E_ANNOTATION")?;
                need(!a.is_empty(), "E_ANNOTATION")?;
                (name, a)
            }
            None => (hdr, ""),
        };
        let mut node = Self {
            anns,
            op: "pass",
            args: vec![],
            routes: vec![],
            handlers: vec![],
            retry: vec![],
        };
        node.parse_body(body)?;
        Ok((id(name)?, node))
    }

    fn parse_body(&mut self, s: &'a str) -> R<()> {
        if let Some(c) = s.strip_prefix("case") {
            self.op = "case";
            self.routes = choices(c)?;
            need(!c.is_empty(), "E_CASE")?;
        } else if let Some(pass) = s.strip_prefix("pass ") {
            self.routes.push(Route::parse(pass)?);
        } else if s.starts_with("let ") || s.starts_with("return ") || s.starts_with("fail(") {
            self.op = if s.starts_with("fail(") {
                "fail"
            } else if s.starts_with("return ") {
                "return"
            } else {
                "pass"
            };
            self.routes.push(Route::parse(s)?);
        } else {
            let fields = split(s, " ", 140)?;
            let (head, tail) = fields.split_first().ok_or("E_BODY")?;
            (self.op, self.args) = call(head)?;
            match (self.op, tail) {
                ("wait" | "until", ["->", _]) => self.routes.push(Route::parse(
                    s.strip_prefix(head)
                        .and_then(|x| x.strip_prefix(' '))
                        .ok_or("E_WAIT")?,
                )?),
                ("report", []) => {}
                ("map" | "parallel" | "loop" | "observe" | "http" | "task", _) => {
                    self.outcomes(s, tail)?
                }
                _ => return Err("E_BODY"),
            }
        }
        Ok(())
    }

    fn outcomes(&mut self, s: &'a str, tail: &[&'a str]) -> R<()> {
        let i = tail.iter().position(|t| *t == "ok").ok_or("E_OK")?;
        need(i == 0 || matches!(self.op, "task" | "http"), "E_RETRY")?;
        self.retry = tail.get(..i).ok_or("E_RETRY")?.to_vec();
        let parts = split(s, " ok ", 2)?;
        let ok = parts.last().ok_or("E_OK")?;
        let before = tail.get(i..).ok_or("E_OUTCOME")?;
        let skip = before
            .iter()
            .position(|x| x.starts_with("err("))
            .ok_or("E_HANDLER")?;
        let handlers = before.get(skip..).ok_or("E_OUTCOME")?;
        need(handlers.len() <= 64, "E_HANDLERS")?;
        let suffix = handlers.join(" ");
        let route = ok
            .strip_suffix(&suffix)
            .and_then(|s| s.strip_suffix(' '))
            .ok_or("E_OUTCOME")?;
        self.routes.push(Route::parse(route)?);
        for handler in handlers {
            let h = handler.strip_prefix("err").ok_or("E_HANDLER")?;
            let fields = fields(wrap(h, '(', ')')?)?;
            let [errors, class, target] = fields.as_slice() else {
                return Err("E_HANDLER");
            };
            id(class)?;
            self.handlers.push((errors, class, id(target)?));
        }
        need(
            self.handlers.last().is_some_and(|(e, _, _)| *e == "[*]"),
            "E_CATCH",
        )
    }

    pub(super) fn targets(&self) -> Vec<&'a str> {
        let exits = self.routes.iter().filter_map(|r| match r.exit {
            Exit::Jump(t) => Some(t),
            _ => None,
        });
        exits
            .chain(self.handlers.iter().map(|(_, _, target)| *target))
            .collect()
    }
}
