//! Source-order loop summaries. A program's graph number space precedes those
//! of subsequent imports, in sorted grant order. Branches cannot choose sites.
use super::*;
use crate::induction::{self, Invariant, Site};

#[derive(Default)]
struct Catalog {
    graphs: u32,
    sites: Vec<Site>,
    rows: Vec<Invariant>,
}
impl Catalog {
    fn collect(&mut self, source: &str) -> R<()> {
        let mut graph = None;
        let mut node = 0_u32;
        let source = one_line(source)?;
        for line in source.lines().skip(1) {
            if line.starts_with("const ") {
                continue;
            }
            if line.starts_with("fn ") {
                graph = Some(self.graphs);
                self.graphs = self.graphs.checked_add(1).ok_or("E_SIZE")?;
                node = 0;
                continue;
            }
            let (_, op) = Node::parse(line)?;
            if op.op == "loop" {
                let limit = pos(op.args.first().ok_or("E_LOOP")?)?;
                let (mut site, mut inv) = induction::counting(limit)?;
                site.key.address = [graph.ok_or("E_GRAPH")?, node, 0];
                inv.key = site.key;
                need(self.sites.len() < 65536, "E_LIMIT")?;
                self.sites.push(site);
                self.rows.push(inv);
            }
            node = node.checked_add(1).ok_or("E_SIZE")?;
        }
        Ok(())
    }
}

fn inputs(source: &str, host: &str) -> R<(Catalog, i64)> {
    let checked = crate::compile(source, host)?;
    let mut catalog = Catalog::default();
    let policy = Json::parse(host)?;
    if policy.key("profile")?.text()? == "vl-proof-1" {
        catalog.collect(source)?;
    } else {
        for grant in policy.key("grants")?.object()?.values() {
            if let Some(child) = grant.object()?.get("flow") {
                catalog.collect(child.key("approved")?.text()?)?;
            }
        }
    }
    need(!catalog.sites.is_empty(), "E_NO_LOOP")?;
    Ok((catalog, checked.proof.fuel()))
}

pub fn counters(source: &str, host: &str) -> R<induction::Certificate> {
    let (c, fuel) = inputs(source, host)?;
    induction::prove(&c.sites, &c.rows, fuel)
}

pub fn verify_counters(source: &str, host: &str, wire: &[u8]) -> R<()> {
    let (c, fuel) = inputs(source, host)?;
    induction::verify_wire(&c.sites, fuel, wire)
}
