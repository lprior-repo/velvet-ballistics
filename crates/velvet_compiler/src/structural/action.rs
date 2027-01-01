use super::fields::caps;
use super::*;

fn code(s: &str) -> Check<()> {
    let first = s.as_bytes().first().ok_or(BAD)?;
    if first.is_ascii_uppercase() {
        return need(
            s.len() <= 64 && s.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'_'),
            BAD,
        );
    }
    let mut parts = s.split("..");
    let lo = unsigned(parts.next().ok_or(BAD)?, 100)?;
    let hi = match parts.next() {
        Some(t) => unsigned(t, lo)?,
        None => lo,
    };
    need(hi <= 599 && parts.next().is_none(), BAD)
}

fn errors(s: &str) -> Check<()> {
    if s == "[*]" {
        return Ok(());
    }
    let keys = bracket(s)?;
    need(!keys.is_empty(), BAD)?;
    for k in keys {
        code(k)?;
    }
    Ok(())
}

fn retries(input: &mut Reader<'_>) -> Check<bool> {
    let mut retry = false;
    if input.peek() == Some(&"  retry none") {
        input.next();
    } else {
        for _ in 0..64 {
            if !input.peek().is_some_and(|s| s.starts_with("  retry ")) {
                break;
            }
            let [on, max, int, bo, cap, jit] = fields(
                line(input)?,
                "retry",
                ["on", "max", "int", "bo", "cap", "jit"],
            )?;
            errors(on)?;
            unsigned(max, 1)?;
            seconds(int)?;
            unsigned(bo, 1)?;
            seconds(cap)?;
            need(matches!(jit, "none" | "full"), BAD)?;
            retry = true;
        }
        need(retry, BAD)?;
    }
    if input.peek().is_some_and(|s| s.starts_with("  ratelimit ")) {
        let [on, w, m] = fields(line(input)?, "ratelimit", ["on", "wait", "max_waits"])?;
        errors(on)?;
        seconds(w)?;
        unsigned(m, 1)?;
        retry = true;
    }
    Ok(retry)
}

fn timing(timeout: &str, hb: &str, idem: &str) -> Check<i64> {
    let t = seconds(timeout)?;
    need(hb == "none" || seconds(hb)? < t, "E_HEARTBEAT")?;
    need(matches!(idem, "none" | "logical"), BAD)?;
    Ok(t)
}

impl<'a> Node<'a> {
    pub(super) fn adapter(&mut self, raw: &str, op: &str) -> Check<()> {
        let (a, c, t) = match op {
            "sink" => {
                let [a, c, t] = fields(raw, op, ["id", "caps", "to"])?;
                (a, c, t)
            }
            "source" | "report" => {
                let keys = if op == "source" {
                    ["id", "caps", "to", "args"]
                } else {
                    ["target", "caps", "to", "value"]
                };
                let [a, c, t, e] = fields(raw, op, keys)?;
                self.expr(e)?;
                (a, c, t)
            }
            _ => return Err(BAD),
        };
        id(a)?;
        caps(c)?;
        seconds(t)?;
        Ok(())
    }

    fn http(&mut self, input: &mut Reader<'a>) -> Check<()> {
        let keys = [
            "m", "target", "path", "caps", "secret", "to", "hb", "idem", "hdr", "qry", "body",
        ];
        let [m, a, path, c, s, to, hb, k, h, q, b] = fields(line(input)?, "http", keys)?;
        id(a)?;
        id(s)?;
        caps(c)?;
        for raw in [path, h, q, b] {
            self.expr(raw)?;
        }
        need(timing(to, hb, k)? <= 60, "E_TIMEOUT")?;
        let retry = retries(input)?;
        match m {
            "GET" | "HEAD" | "OPTIONS" => Ok(()),
            "PUT" | "POST" | "DELETE" | "PATCH" => need(!retry || k == "logical", "E_IDEM"),
            _ => Err(BAD),
        }
    }

    fn invoke(&mut self, input: &mut Reader<'a>) -> Check<()> {
        let keys = ["mode", "act", "caps", "to", "hb", "idem", "token", "args"];
        let [m, a, c, to, hb, k, token, expr] = fields(line(input)?, "invoke", keys)?;
        id(a)?;
        caps(c)?;
        timing(to, hb, k)?;
        need(
            matches!(m, "req" | "sync" | "token") && matches!(token, "ctx.task.token" | "none"),
            BAD,
        )?;
        need((m == "token") == (token == "ctx.task.token"), "E_TOKEN")?;
        self.expr(expr)?;
        retries(input)?;
        Ok(())
    }

    fn mapping(&mut self, input: &mut Reader<'a>) -> Check<()> {
        let keys = ["mode", "label", "max_items", "conc", "tol_cnt", "tol_pct"];
        let [mode, label, max, width, tol, pct] = fields(line(input)?, "map", keys)?;
        id(label)?;
        let n = unsigned(max, 1)?;
        need(n <= 1000000 && unsigned(width, 1)? <= n.min(10000), "E_MAP")?;
        need(unsigned(tol, 0)? <= n && unsigned(pct, 0)? <= 100, "E_TOL")?;
        need(matches!(mode, "lane" | "child_run"), BAD)?;
        if mode == "child_run" {
            need(label.len() <= 40 && self.uses.is_empty(), "E_ISOLATION")?;
        }
        let raw = line(input)?;
        if raw.starts_with("items ") {
            let [e] = fields(raw, "items", ["value"])?;
            self.expr(e)?;
        } else {
            self.adapter(raw, "source")?;
        }
        let [e] = fields(line(input)?, "selector", ["value"])?;
        self.expr(e)?;
        let b = line(input)?;
        if b != "batcher none" {
            let [n, m, x] = fields(b, "batcher", ["max_items", "max_bytes", "input"])?;
            unsigned(n, 1)?;
            unsigned(m, 1)?;
            self.expr(x)?;
        }
        let [g] = fields(line(input)?, "processor", ["graph"])?;
        self.children.push(id(g)?);
        let s = line(input)?;
        if s != "sink collect" {
            self.adapter(s, "sink")?;
        }
        Ok(())
    }

    fn branches(&mut self, input: &mut Reader<'a>) -> Check<()> {
        let mut labels = BTreeSet::new();
        for _ in 0..64 {
            if !input.peek().is_some_and(|s| s.starts_with("  branch ")) {
                break;
            }
            let [name, g, e] = fields(line(input)?, "branch", ["id", "graph", "arg"])?;
            need(labels.insert(id(name)?), "E_DUPLICATE")?;
            self.children.push(id(g)?);
            self.expr(e)?;
        }
        need(self.children.len() >= 2, BAD)
    }

    pub(super) fn action(&mut self, input: &mut Reader<'a>) -> Check<()> {
        match self.kind {
            "http" => self.http(input)?,
            "task" => self.invoke(input)?,
            "map" => self.mapping(input)?,
            "parallel" => self.branches(input)?,
            "loop" => {
                let [n, x, g, test, end] = fields(
                    line(input)?,
                    "loop",
                    ["max", "init", "graph", "until", "exhausted"],
                )?;
                unsigned(n, 1)?;
                self.expr(x)?;
                self.expr(parens(test)?)?;
                self.children.push(id(g)?);
                need(matches!(end, "return" | "fail"), BAD)?;
            }
            "observe" => {
                let [kind] = fields(line(input)?, "observe", ["kind"])?;
                need(matches!(kind, "time" | "random" | "uuid"), BAD)?;
            }
            _ => return Err(BAD),
        }
        self.route(line(input)?, "ok")?;
        let mut caught = false;
        for _ in 0..64 {
            if !input.peek().is_some_and(|s| s.starts_with("  err ")) {
                break;
            }
            need(!caught, "E_CATCH")?;
            let [on, class, target] = fields(line(input)?, "err", ["on", "class", "next"])?;
            errors(on)?;
            id(class)?;
            self.links.push((id(target)?, true));
            caught = on == "[*]";
        }
        need(caught, "E_CATCH")
    }
}
