//! Expansion only. Semantic acceptance always requires a host contract.
use super::*;

#[derive(Default)]
struct Body {
    uses: BTreeSet<String>,
    sets: BTreeSet<String>,
    lines: Vec<String>,
}

impl Body {
    fn expr(&mut self, s: &str) -> R<String> {
        for path in expr::reads(s)? {
            if let Some(rest) = path.strip_prefix("v.") {
                self.uses
                    .insert(rest.split('.').next().ok_or("E_PATH")?.to_owned());
            } else {
                self.uses.insert(path);
            }
        }
        expr::expand(s)
    }

    fn route(&mut self, r: &Route<'_>, prefix: &str) -> R<()> {
        let mut binds = Vec::new();
        for (k, v) in &r.updates {
            self.sets.insert((*k).to_owned());
            binds.push(format!("{k}={}", self.expr(v)?));
        }
        let tail = match r.exit {
            Exit::Return(out) => format!("succeed={}", self.expr(out)?),
            Exit::Fail(code, cause) => {
                format!("fail={} cause={}", self.expr(code)?, self.expr(cause)?)
            }
            Exit::Jump(key) => format!("next={key}"),
        };
        self.lines
            .push(format!("{prefix} set=[{}] {tail}", binds.join(",")));
        Ok(())
    }

    fn simple(&mut self, n: &Node<'_>) -> R<()> {
        let r = n.routes.first().ok_or("E_ROUTE")?;
        let line = match (n.op, &r.exit, n.args.as_slice()) {
            ("return", Exit::Return(e), []) => format!("succeed out={}", self.expr(e)?),
            ("fail", Exit::Fail(code, cause), []) => {
                format!("fail err={} cause={}", self.expr(code)?, self.expr(cause)?)
            }
            ("wait" | "until", Exit::Jump(next), [arg]) => {
                let mode = if n.op == "wait" { "dur" } else { "until" };
                format!("wait {mode}={} next={next}", self.expr(arg)?)
            }
            ("pass", _, []) => return self.route(r, "pass"),
            ("case", _, []) => {
                for route in &n.routes {
                    let label = match route.guard {
                        Some(g) => format!("when cond=({})", self.expr(g)?),
                        None => "else".to_owned(),
                    };
                    self.route(route, &label)?;
                }
                return Ok(());
            }
            _ => return Err("E_NODE"),
        };
        self.lines.push(line);
        Ok(())
    }

    fn map(&mut self, args: &[&str]) -> R<()> {
        let [
            mode,
            label,
            max,
            c,
            tol,
            pct,
            source,
            sel,
            batch,
            child,
            sink,
        ] = args
        else {
            return Err("E_MAP");
        };
        self.lines.push(format!(
            "map mode={mode} label={label} max_items={max} conc={c} tol_cnt={tol} tol_pct={pct}"
        ));
        let (k, a) = call(source)?;
        let line = match (k, a.as_slice()) {
            ("items", [e]) => format!("items value={}", self.expr(e)?),
            ("source", [id, c, to, e]) => {
                format!("source id={id} caps={c} to={to} args={}", self.expr(e)?)
            }
            _ => return Err("E_SOURCE"),
        };
        self.lines.push(line);
        let selector = self.expr(sel)?;
        self.lines.push(format!("selector value={selector}"));
        if *batch == "none" {
            self.lines.push("batcher none".into());
        } else {
            let ("batch", args) = call(batch)? else {
                return Err("E_BATCH");
            };
            let [n, b, e] = args.as_slice() else {
                return Err("E_BATCH");
            };
            let expr = self.expr(e)?;
            self.lines
                .push(format!("batcher max_items={n} max_bytes={b} input={expr}"));
        }
        self.lines.push(format!("processor graph={child}"));
        if *sink == "collect" {
            self.lines.push("sink collect".into());
        } else {
            let ("sink", args) = call(sink)? else {
                return Err("E_SINK");
            };
            let [id, c, to] = args.as_slice() else {
                return Err("E_SINK");
            };
            self.lines.push(format!("sink id={id} caps={c} to={to}"));
        }
        Ok(())
    }

    fn op(&mut self, n: &Node<'_>) -> R<()> {
        let line = match (n.op, n.args.as_slice()) {
            ("observe", [k]) => format!("observe kind={k}"),
            ("report", [id, c, t, e]) => {
                format!("report target={id} caps={c} to={t} value={}", self.expr(e)?)
            }
            ("loop", [n, e, g, test, mode]) => format!(
                "loop max={n} init={} graph={g} until=({}) exhausted={mode}",
                self.expr(e)?,
                self.expr(test)?
            ),
            ("map", args) => return self.map(args),
            ("parallel", args) => {
                for a in args {
                    let (key, callsite) = a.split_once('=').ok_or("E_BRANCH")?;
                    let (graph, vals) = call(callsite)?;
                    let [arg] = vals.as_slice() else {
                        return Err("E_BRANCH");
                    };
                    let value = self.expr(arg)?;
                    self.lines
                        .push(format!("branch id={key} graph={graph} arg={value}"));
                }
                return Ok(());
            }
            ("task", [m, a, c, to, hb, key, t, e]) => {
                let value = self.expr(e)?;
                format!(
                    "invoke mode={m} act={a} caps={c} to={to} hb={hb} idem={key} token={t} args={value}"
                )
            }
            ("http", [m, a, path, c, s, to, hb, key, h, q, b]) => {
                let path = self.expr(path)?;
                let (h, q, b) = (self.expr(h)?, self.expr(q)?, self.expr(b)?);
                let base = format!("http m={m} target={a} path={path} caps={c} secret={s}");
                format!("{base} to={to} hb={hb} idem={key} hdr={h} qry={q} body={b}")
            }
            _ => return Err("E_OPERATION"),
        };
        self.lines.push(line);
        Ok(())
    }

    fn retry(&mut self, n: &Node<'_>) -> R<()> {
        if n.retry.first().is_none_or(|s| !s.starts_with("retry(")) {
            self.lines.push("retry none".into());
        }
        for rule in &n.retry {
            let (op, parts) = call(rule)?;
            self.lines.push(match (op, parts.as_slice()) {
                ("retry", [e, m, t, b, c, j]) => {
                    format!("retry on={e} max={m} int={t} bo={b} cap={c} jit={j}")
                }
                ("rate", [e, w, m]) => format!("ratelimit on={e} wait={w} max_waits={m}"),
                _ => return Err("E_RETRY"),
            });
        }
        Ok(())
    }

    fn write(mut self, n: &Node<'_>, key: &str, out: &mut String) -> R<()> {
        if matches!(n.op, "case" | "pass" | "return" | "fail" | "wait" | "until") {
            self.simple(n)?;
        } else {
            self.op(n)?;
            if matches!(n.op, "http" | "task") {
                self.retry(n)?;
            }
            if let Some(r) = n.routes.first() {
                self.route(r, "ok")?;
            }
            for (e, c, t) in &n.handlers {
                self.lines.push(format!("err on={e} class={c} next={t}"));
            }
        }
        let kind = match n.op {
            "return" => "succeed",
            "until" => "wait",
            "case" => "choice",
            "report" => "report_fail",
            k => k,
        };
        annotations::parse(n.anns)?;
        let mut anns = BTreeMap::new();
        for raw in fields(n.anns)? {
            let (k, _) = raw.split_once(':').ok_or("E_ANNOTATION")?;
            need(self.uses.contains(k) || self.sets.contains(k), "E_UNUSED")?;
            anns.insert(k, raw);
        }
        let reads = listing(&self.uses, &anns);
        let writes = listing(&self.sets, &anns);
        out.push_str(&format!(
            "node {key} kind={kind} uses=[{reads}] sets=[{writes}]\n"
        ));
        for line in self.lines {
            out.push_str(&format!("  {line}\n"));
        }
        Ok(())
    }
}

fn listing(items: &BTreeSet<String>, annotations: &BTreeMap<&str, &str>) -> String {
    items
        .iter()
        .map(|k| match annotations.get(k.as_str()) {
            Some(a) => *a,
            None => k.as_str(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Lower a dense Flow file to the B2 interchange spelling, without dispatch.
///
/// # Errors
/// Reject malformed grammar or oversized expansion. Full checking requires compile.
pub fn expand(source: &str) -> R<String> {
    let program = Program::read(source)?;
    let mut lines = source.lines();
    let header = lines
        .next()
        .and_then(|s| s.strip_prefix("flow "))
        .ok_or("E_FLOW")?;
    let (name, _) = call(header)?;
    let mut out = format!(
        "wf v=1 name={name} to={}s max_bytes={} root={}\n",
        program.timeout, program.cap, program.root
    );
    let mut graph = program.graph(program.root)?;
    for line in lines {
        if let Some(raw) = line.strip_prefix("const ") {
            let (key, e) = raw.split_once('=').ok_or("E_CONST")?;
            out.push_str(&format!("const {key}={}\n", expr::expand(e)?));
        } else if let Some(raw) = line.strip_prefix("fn ") {
            let (name, _) = raw.split_once('(').ok_or("E_FN")?;
            graph = program.graph(name)?;
            graph.order()?;
            out.push_str(&format!(
                "graph {name} input={} result={} start={}\n",
                graph.arg, graph.post, graph.start
            ));
        } else {
            let key = line.split(['[', ':']).next().ok_or("E_NODE")?;
            Body::default().write(graph.nodes.get(key).ok_or("E_NODE")?, key, &mut out)?;
        }
        need(out.len() <= 1048576, "E_SIZE")?;
    }
    need(out.lines().all(|v| v.len() < 16384), "E_LINE")?;
    Ok(out)
}
