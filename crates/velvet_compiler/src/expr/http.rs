//! Check literal path fragments across concatenations and conditional joins.
//! Unknown text still needs the adapter's final validation before dispatch.
use super::{Check, Env, Expr, Ty, need, parse, path};
use std::collections::BTreeSet;

const ERROR: &str = "E_PATH";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Segment {
    Start,
    Root,
    Empty,
    Dot,
    Parent,
    Other,
}

impl Segment {
    fn advance(self, c: char) -> Check<Self> {
        use Segment::{Dot, Empty, Other, Parent, Root, Start};
        match (self, c) {
            (_, '?' | '#' | '\\' | '%') => Err(ERROR),
            _ if c.is_control() || c.is_whitespace() => Err(ERROR),
            (Start, '/') => Ok(Root),
            (Start, _) | (Root | Dot | Parent, '/') => Err(ERROR),
            (_, '/') => Ok(Empty),
            (Empty | Root, '.') => Ok(Dot),
            (Dot, '.') => Ok(Parent),
            _ => Ok(Other),
        }
    }
}

type States = BTreeSet<Segment>;

fn advance(states: &States, s: &str) -> Check<States> {
    states
        .iter()
        .map(|st| s.chars().try_fold(*st, Segment::advance))
        .collect()
}

fn fragment(e: &Expr, env: &Env, states: &States) -> Check<States> {
    match e {
        Expr::Text(s) => return advance(states, s),
        Expr::Call(name, _) if name == "decimal" => return advance(states, "0"),
        Expr::Path(s) => {
            if let Ty::Labels(labels) = path(s, env)? {
                let mut next = States::new();
                for value in labels {
                    next.extend(advance(states, value)?);
                }
                return Ok(next);
            }
        }
        _ => {}
    }
    // The next known slash restores a segment boundary after dynamic text.
    Ok(States::from([Segment::Other]))
}

enum Job<'a> {
    Visit(&'a Expr),
    Alternate(&'a Expr, States),
    Join(States),
}

pub(crate) fn http_path(raw: &str, env: &Env) -> Check<()> {
    let tree = parse::parse(raw)?;
    let mut jobs = vec![Job::Visit(&tree)];
    let mut states = States::from([Segment::Start]);
    while let Some(job) = jobs.pop() {
        match job {
            Job::Alternate(other, initial) => {
                jobs.extend([Job::Join(states), Job::Visit(other)]);
                states = initial;
            }
            Job::Join(left) => states.extend(left),
            Job::Visit(e) => {
                if let Expr::Call(op, children) = e {
                    match (op.as_str(), children.as_slice()) {
                        ("concat", [a, b]) => {
                            jobs.extend([Job::Visit(b), Job::Visit(a)]);
                            continue;
                        }
                        ("ifelse", [_, a, b]) => {
                            jobs.extend([Job::Alternate(b, states.clone()), Job::Visit(a)]);
                            continue;
                        }
                        _ => {}
                    }
                }
                states = fragment(e, env, &states)?;
            }
        }
    }
    need(
        !states.is_empty()
            && states
                .iter()
                .all(|s| !matches!(s, Segment::Start | Segment::Dot | Segment::Parent)),
        ERROR,
    )
}
