//! Type and refinement checker for the three-node scoring graph.
use super::{BTreeMap, Expr, Ty, check, check_output, parse};
use crate::lattice::Constraint;

type Checked<T> = Result<T, &'static str>;
const PREFIX: &str = "wf v=1 name=review to=5s max_bytes=65536 root=main
graph main input=batch result=decision start=score
node score kind=pass uses=[in.limit:(int&>=0&<=100),in.rows] sets=[points:(";
const BINDING: &str = ")]
  pass set=[points=";
const SUFFIX: &str = "] next=decide
node decide kind=choice uses=[points] sets=[label:(\"hold\"|\"ship\")]
  when cond=(v.points>=80) set=[label=\"ship\"] next=finish
  else set=[label=\"hold\"] next=finish
node finish kind=succeed uses=[label] sets=[]
  succeed out=v.label
";

/// Check the scoring graph with public inputs from the first example in VL1.2.
/// Returns the inferred points domain. The host must validate all input values.
/// This check does not authorize any deployment or external call.
///
/// # Errors
/// Rejects a different graph, undeclared reads, invalid contracts and unproved output bounds.
pub fn check_scoring(source: &str) -> Checked<Ty> {
    if source.len() > 16384 {
        return Err("E_SIZE");
    }
    let middle = source
        .strip_prefix(PREFIX)
        .and_then(|s| s.strip_suffix(SUFFIX))
        .ok_or("E_PROFILE")?;
    let (annotation, expression) = middle.split_once(BINDING).ok_or("E_SYNTAX")?;
    reads(&parse::parse(expression)?)?;
    let host = Constraint::integer(0, 10000);
    let points = check_output(expression, &inputs(), &host, annotation)?;
    decision(&points)?;
    Ok(points)
}

pub(super) fn inputs() -> BTreeMap<String, Ty> {
    let row = Ty::Record(BTreeMap::from([
        ("ok".into(), Ty::Bool),
        ("score".into(), Ty::Int(0, 100)),
    ]));
    BTreeMap::from([
        ("in.limit".into(), Ty::Int(0, 100)),
        ("in.rows".into(), Ty::List(Box::new(row), 0, 100)),
    ])
}

fn reads(expr: &Expr) -> Checked<()> {
    let mut todo = vec![expr];
    let mut seen = (false, false);
    while let Some(e) = todo.pop() {
        match e {
            Expr::Path(p) if p == "in.limit" => seen.0 = true,
            Expr::Path(p) if p == "in.rows" => seen.1 = true,
            Expr::Call(_, args) | Expr::List(args) => todo.extend(args),
            _ => {}
        }
    }
    if seen != (true, true) {
        return Err("E_USES");
    }
    Ok(())
}

fn decision(points: &Ty) -> Checked<()> {
    let env = BTreeMap::from([("v.points".into(), points.clone())]);
    if check("v.points>=80", &env)? != Ty::Bool {
        return Err("E_TYPE");
    }
    let allowed = Constraint::labels(&["hold", "ship"])?;
    let labels = "\"hold\"|\"ship\"";
    check_output("v.points>=80?\"ship\":\"hold\"", &env, &allowed, labels)?;
    Ok(())
}

#[test]
fn reject_missing_reads_and_intersecting_ranges() {
    let text = |body: &str| format!("{PREFIX}int&>=0&<=100{BINDING}{body}{SUFFIX}");
    assert_eq!(check_scoring(&text("in.rows.size()")), Err("E_USES"));
    assert_eq!(
        check_scoring(&text("in.rows.size()+in.limit")),
        Err("E_UNPROVED")
    );
    assert_eq!(
        check_scoring(&text("in.rows.size()>=in.limit?100:0")),
        Ok(Ty::Int(0, 100))
    );
}
