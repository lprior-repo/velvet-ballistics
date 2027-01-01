//! Static checking for Dense Flow. No workflow action is executed.
use crate::{Check as R, Cost, Env, Json, Proof, Ty, expr, need, schemas};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
mod syntax;
use syntax::*;
mod parse;
use parse::{Graph, Program};
mod counts;
use counts::{Local, Metrics};
mod annotations;
mod counters;
mod coverage;
mod edges;
pub use counters::{counters, verify_counters};
mod effects;
mod emit;
mod errors;
mod regions;
#[cfg(test)]
mod spelled_tests;
#[cfg(test)]
mod tests;
mod view;
pub use emit::expand;
pub use view::{Accepted, Leave, Operation, Path, Step, accept};

const LIMITS: [&str; 14] = [
    "seconds",
    "max_bytes",
    "max_loop",
    "recoveries",
    "lookups_per_intent",
    "heartbeats_per_attempt",
    "node_visits",
    "loop_iterations",
    "processors",
    "sends",
    "worker_lanes",
    "handles",
    "scheduling_units",
    "fuel",
];

struct Context<'s, 'h> {
    visited: crate::coverage::Ledger,
    program: &'h Program<'s>,
    host: &'h Json,
    proof: &'h mut Proof,
    types: Env,
    constants: Ty,
    claimed: BTreeSet<String>,
    observed: BTreeSet<String>,
    exhausted: BTreeSet<String>,
    labels: BTreeSet<&'s str>,
    jobs: Vec<(&'s str, Ty, u8)>,
    owners: BTreeSet<&'s str>,
    site: String,
    depth: u8,
    reads: BTreeSet<String>,
}

/// The one-line form of either authored form. A spelled-out file passes the grammar
/// check and must be the exact expansion of its one-line form, so that the checker
/// judges the program that the host approved.
fn one_line(source: &str) -> R<Cow<'_, str>> {
    if !source.starts_with("wf v=1 ") {
        return Ok(Cow::Borrowed(source));
    }
    crate::structural::check(source)?;
    let dense = crate::structural::dense(source)?;
    need(expand(&dense)? == source, "E_CANONICAL")?;
    Ok(Cow::Owned(dense))
}

/// Verify Dense Flow against an independently supplied manifest.
///
/// # Errors
/// Returns an error for any unsupported syntax, missing permission or unproved bound.
pub fn compile(source: &str, host: &Json, p: &mut Proof) -> R<(Ty, Ty, Cost)> {
    let dense = one_line(source)?;
    let program = Program::read(&dense)?;
    need(
        host.key("approved")?.text()? == source && host.key("profile")?.text()? == "vl-proof-1",
        "E_POLICY",
    )?;
    let limits = host.key("limits")?;
    limits.keys(&LIMITS)?;
    for key in LIMITS {
        need(limits.key(key)?.int()? >= 0, "E_LIMIT")?;
    }
    let cap = limits.key("max_bytes")?.int()?;
    need(
        program.cap <= cap && program.timeout <= limits.key("seconds")?.int()?,
        "E_LIMIT",
    )?;
    let types = schemas(host, cap)?;
    let mut ctx = Context {
        visited: crate::coverage::Ledger::default(),
        program: &program,
        host,
        proof: p,
        types,
        constants: Ty::Record(Env::new()),
        claimed: BTreeSet::new(),
        observed: BTreeSet::new(),
        exhausted: BTreeSet::new(),
        labels: BTreeSet::new(),
        jobs: vec![],
        owners: BTreeSet::new(),
        site: String::from("header"),
        depth: 0,
        reads: BTreeSet::new(),
    };
    let result = ctx.run()?;
    coverage::required(&program)?.reconcile(ctx.visited, p)?;
    let full = expand(&dense)?;
    crate::structural::check(&full)?;
    p.note("expanded", &full)?;
    Ok(result)
}

impl<'s> Context<'s, '_> {
    fn run(&mut self) -> R<(Ty, Ty, Cost)> {
        let program = self.program;
        let root = program.graph(program.root)?;
        need(
            root.arg == self.host.key("root")?.text()?
                && root.post == self.host.key("post")?.text()?,
            "E_ROOT",
        )?;
        self.errors()?;
        self.init_constants()?;
        let input = self.ty(root.arg)?;
        let output = self.enqueue(program.root, input.clone())?;
        let mut schedules = vec![];
        for i in 0..program.graphs.len() {
            let (name, arg, depth) = self.jobs.get(i).cloned().ok_or("E_ORPHAN")?;
            self.depth = depth;
            schedules.push((name, self.graph(name, arg)?));
        }
        self.complete()?;
        let mut costs = BTreeMap::new();
        for (graph, order) in schedules.into_iter().rev() {
            let total = counts::resolve(graph, program.graph(graph)?, order, &costs, self)?;
            costs.insert(graph, total);
        }
        let total = costs.get(program.root).ok_or("E_ROOT")?;
        Ok((input, output, total.finish(self)?))
    }

    fn complete(&self) -> R<()> {
        need(
            self.claimed.len() == self.host.key("grants")?.object()?.len(),
            "E_GRANT",
        )?;
        need(
            self.observed.len() == self.host.key("observe")?.object()?.len(),
            "E_OBSERVE",
        )?;
        let expected = self.host.key("returns")?.array()?;
        need(expected.len() == self.exhausted.len(), "E_EXHAUST")?;
        for (a, b) in expected.iter().zip(&self.exhausted) {
            need(a.text()? == b, "E_EXHAUST")?;
        }
        Ok(())
    }

    fn init_constants(&mut self) -> R<()> {
        let mut constants = Env::new();
        for (key, expr) in &self.program.constants {
            let env = Env::from([("c".into(), Ty::Record(constants.clone()))]);
            constants.insert((*key).into(), self.eval(expr, &env)?);
        }
        self.constants = Ty::Record(constants);
        self.constants.fits(self.program.cap)
    }

    fn limit(&self, key: &str) -> R<i64> {
        self.host.key("limits")?.key(key)?.int()
    }
    fn ty(&self, name: &str) -> R<Ty> {
        self.types.get(name).cloned().ok_or("E_TYPE")
    }
    fn eval(&mut self, raw: &str, env: &Env) -> R<Ty> {
        self.reads.extend(expr::reads(raw)?);
        let t = expr::infer(raw, env, self.program.cap, self.proof)?;
        t.fits(self.program.cap)?;
        Ok(t)
    }

    fn enqueue(&mut self, name: &'s str, arg: Ty) -> R<Ty> {
        let graph = self.program.graph(name)?;
        need(self.owners.insert(name) && self.depth < 16, "E_OWNER")?;
        let output = self.ty(graph.post)?;
        need(arg.subset(&self.ty(graph.arg)?), "E_INPUT")?;
        arg.fits(self.program.cap)?;
        output.fits(self.program.cap)?;
        self.jobs
            .push((name, arg, self.depth.checked_add(1).ok_or("E_DEPTH")?));
        Ok(output)
    }

    fn graph(&mut self, name: &'s str, input: Ty) -> R<Vec<(&'s str, Local<'s>)>> {
        let g = self.program.graph(name)?;
        let order = g.order()?;
        let post = self.ty(g.post)?;
        let env = edges::initial(input, self.constants.clone());
        let mut incoming = BTreeMap::from([(g.start, env)]);
        let mut costs = Vec::new();
        for key in order {
            self.site = format!("{name}.{key}");
            let node = g.nodes.get(key).ok_or("E_NODE")?;
            self.proof.note(&self.site, node.op)?;
            self.reads.clear();
            let env = incoming.remove(key).ok_or("E_EDGE")?;
            let local = self.check_node(node, env, &post, &mut incoming)?;
            costs.push((key, local));
        }
        need(incoming.is_empty(), "E_GRAPH")?;
        Ok(costs)
    }
}

/// Identify multi-lane Maps when checking imported effect isolation.
///
/// # Errors
/// Invalid Flow sources and malformed map arguments are refused.
pub fn concurrent(source: &str) -> R<bool> {
    let dense = one_line(source)?;
    let program = Program::read(&dense)?;
    let mut found = false;
    for graph in program.graphs.values() {
        for node in graph.nodes.values().filter(|v| v.op == "map") {
            found |= pos(node.args.get(3).ok_or("E_MAP")?)? > 1;
        }
    }
    Ok(found)
}
