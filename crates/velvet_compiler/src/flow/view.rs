//! A checked workflow as owned data, for a compiler back end. The only way to make
//! an [`Accepted`] is [`accept`], so a back end cannot receive an unchecked program.
use super::*;
use crate::{Evidence, Expr};

/// How a route leaves its node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leave {
    Next(String),
    Succeed(Expr),
    Fail(Expr, Expr),
}

/// Fresh slots in written order, then the exit. All read the same entry snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub updates: Vec<(String, Expr)>,
    pub leave: Leave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    Route(Path),
    Choice {
        arms: Vec<(Expr, Path)>,
        otherwise: Path,
    },
    /// A kind that this view carries by its B2 name only.
    Other(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub name: String,
    pub operation: Operation,
}

/// A workflow that its host contract accepts.
#[derive(Debug)]
pub struct Accepted {
    name: String,
    seconds: i64,
    input: Ty,
    output: Ty,
    constants: Vec<(String, Expr)>,
    root: String,
    steps: Vec<Step>,
    evidence: Evidence,
}

impl Accepted {
    pub fn name(&self) -> &str {
        &self.name
    }
    /// The root deadline that the source declares.
    pub fn seconds(&self) -> i64 {
        self.seconds
    }
    pub fn input(&self) -> &Ty {
        &self.input
    }
    pub fn output(&self) -> &Ty {
        &self.output
    }
    /// Constants in declaration order. Each reads earlier constants only.
    pub fn constants(&self) -> &[(String, Expr)] {
        &self.constants
    }
    pub fn root(&self) -> &str {
        &self.root
    }
    /// Steps of the root graph. Every edge points to a later step.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

fn path(route: &Route<'_>) -> R<Path> {
    let mut updates = Vec::new();
    for (name, raw) in &route.updates {
        updates.push(((*name).to_owned(), Expr::parse(raw)?));
    }
    let leave = match route.exit {
        Exit::Jump(next) => Leave::Next(next.to_owned()),
        Exit::Return(raw) => Leave::Succeed(Expr::parse(raw)?),
        Exit::Fail(code, cause) => Leave::Fail(Expr::parse(code)?, Expr::parse(cause)?),
    };
    Ok(Path { updates, leave })
}

fn choice(routes: &[Route<'_>]) -> R<Operation> {
    let (last, guarded) = routes.split_last().ok_or("E_ELSE")?;
    let mut arms = Vec::new();
    for route in guarded {
        let guard = route.guard.ok_or("E_ARM")?;
        arms.push((Expr::parse(guard)?, path(route)?));
    }
    Ok(Operation::Choice {
        arms,
        otherwise: path(last)?,
    })
}

fn operation(node: &Node<'_>) -> R<Operation> {
    Ok(Operation::Other(match node.op {
        "pass" | "return" | "fail" => {
            let route = node.routes.first().ok_or("E_ROUTE")?;
            return path(route).map(Operation::Route);
        }
        "case" => return choice(&node.routes),
        "wait" | "until" => "wait",
        "task" => "task",
        "http" => "http",
        "parallel" => "parallel",
        "map" => "map",
        "loop" => "loop",
        "observe" => "observe",
        "report" => "report_fail",
        _ => return Err("E_OP"),
    }))
}

fn steps(graph: &Graph<'_>) -> R<Vec<Step>> {
    let mut out = Vec::new();
    for key in graph.order()? {
        let node = graph.nodes.get(key).ok_or("E_NODE")?;
        out.push(Step {
            name: key.to_owned(),
            operation: operation(node)?,
        });
    }
    Ok(out)
}

/// Check one workflow against its host contract and return what may be lowered.
///
/// # Errors
/// Everything that [`crate::compile`] refuses, and contracts of other profiles.
pub fn accept(source: &str, policy: &str) -> R<Accepted> {
    let evidence = crate::compile(source, policy)?;
    let host = Json::parse(policy)?;
    need(host.key("profile")?.text()? == "vl-proof-1", "E_PROFILE")?;
    let dense = one_line(source)?;
    let program = Program::read(&dense)?;
    let header = dense.lines().next().ok_or("E_FLOW")?;
    let (name, _) = call(header.strip_prefix("flow ").ok_or("E_FLOW")?)?;
    let types = schemas(&host, host.key("limits")?.key("max_bytes")?.int()?)?;
    let graph = program.graph(program.root)?;
    let constants = program
        .constants
        .iter()
        .map(|(key, raw)| Ok(((*key).to_owned(), Expr::parse(raw)?)))
        .collect::<R<_>>()?;
    Ok(Accepted {
        name: name.to_owned(),
        seconds: program.timeout,
        input: types.get(graph.arg).cloned().ok_or("E_TYPE")?,
        output: types.get(graph.post).cloned().ok_or("E_TYPE")?,
        constants,
        root: program.root.to_owned(),
        steps: steps(graph)?,
        evidence,
    })
}
