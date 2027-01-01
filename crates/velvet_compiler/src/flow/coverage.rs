use super::*;
use crate::coverage::Ledger;

pub(super) fn required(program: &Program<'_>) -> R<Ledger> {
    let mut all = Ledger::default();
    for (graph, body) in &program.graphs {
        for (name, node) in &body.nodes {
            register(&mut all, &format!("{graph}.{name}"), node)?;
        }
    }
    Ok(all)
}

fn register(all: &mut Ledger, site: &str, node: &Node<'_>) -> R<()> {
    all.add(format!(
        "{site} op {} {:?} {:?}",
        node.op, node.args, node.retry
    ))?;
    let jumps = node.routes.iter().filter_map(|r| match r.exit {
        Exit::Jump(t) => Some(t),
        _ => None,
    });
    for (i, t) in jumps.chain(node.handlers.iter().map(|h| h.2)).enumerate() {
        all.add(format!("{site} rank {i} {t}"))?;
    }
    for (i, (_, _, target)) in node.handlers.iter().enumerate() {
        all.add(format!("{site} err {i} {target}"))?;
    }
    for (i, route) in node.routes.iter().enumerate() {
        match route.exit {
            Exit::Jump(t) => all.add(format!("{site} jump {i} {t}"))?,
            Exit::Fail(..) => all.add(format!("{site} fail {i}"))?,
            Exit::Return(_) => all.add(format!("{site} return {i}"))?,
        }
        if route.guard.is_some() {
            all.add(format!("{site} guard {i} {:?}", route.guard))?;
        }
        for (name, _) in &route.updates {
            all.add(format!("{site} write {i} {name}"))?;
        }
    }
    Ok(())
}
