//! Expression reads and the equal form used to count density claims.

use std::collections::BTreeSet;

use crate::ast::{
    Assertion, BinOp, Claim, Expr, ExprNode, Outcomes, RelOp, Route, State, StateKind,
};

/// Whether an expression reads a root name outside all local bindings.
#[must_use]
pub(super) fn expr_reads(expr: &Expr, root: &str) -> bool {
    reads(expr, root, &BTreeSet::new())
}

#[must_use]
pub(super) fn assertion_reads(assertion: &Assertion, roots: &[&str]) -> bool {
    roots.iter().any(|root| expr_reads(&assertion.cond, root))
}

#[must_use]
pub(super) fn eligible(assertion: &Assertion) -> bool {
    match assertion.claim {
        Claim::Requires => assertion_reads(assertion, &["in"]),
        Claim::Ensures => assertion_reads(assertion, &["out"]),
        Claim::Expect => assertion_reads(assertion, &["res"]),
        Claim::Assert | Claim::Never => assertion_reads(assertion, &["in", "v"]),
    }
}

/// The equal form from Assertions, "What counts". Spans are not semantic.
#[must_use]
pub(super) fn equal_form(assertion: &Assertion) -> String {
    let expression = if assertion.claim == Claim::Never {
        format!("!({})", canonical(&assertion.cond))
    } else {
        canonical(&assertion.cond)
    };
    format!("{:?}:{expression}", claim_name(assertion.claim))
}

fn claim_name(claim: Claim) -> &'static str {
    match claim {
        Claim::Requires => "requires",
        Claim::Ensures => "ensures",
        Claim::Assert | Claim::Never => "assert",
        Claim::Expect => "expect",
    }
}

pub(super) fn canonical(expr: &Expr) -> String {
    match &expr.node {
        ExprNode::Int(value) => value.to_string(),
        ExprNode::Decimal(value) => format!("decimal({value})"),
        ExprNode::Text(value) => format!("{value:?}"),
        ExprNode::Bool(value) => value.to_string(),
        ExprNode::Null => "null".to_owned(),
        ExprNode::Unit => "unit".to_owned(),
        ExprNode::Name(name) => name.clone(),
        ExprNode::TypeArg(name) => format!("#{}", name.text),
        ExprNode::Not(inner) => format!("!{}", canonical(inner)),
        ExprNode::Neg(inner) => format!("-{}", canonical(inner)),
        ExprNode::Binary(op, left, right) => binary(*op, left, right),
        ExprNode::If(condition, yes, no) => format!(
            "({}?{}:{})",
            canonical(condition),
            canonical(yes),
            canonical(no)
        ),
        ExprNode::Select(base, name) => format!("{}.{}", canonical(base), name.text),
        ExprNode::Index(base, index) => {
            format!("{}[{}]", canonical(base), canonical(index))
        }
        ExprNode::Macro { on, op, bind, body } => format!(
            "{}.{:?}({},{})",
            canonical(on),
            op,
            bind.text,
            canonical(body)
        ),
        ExprNode::Let { bind, value, body } => format!(
            "let({},{},{})",
            bind.text,
            canonical(value),
            canonical(body)
        ),
        ExprNode::Fold {
            left,
            list,
            seed,
            acc,
            item,
            body,
        } => format!(
            "{}({},{},{},{},{})",
            if *left { "foldl" } else { "fold" },
            canonical(list),
            canonical(seed),
            acc.text,
            item.text,
            canonical(body)
        ),
        ExprNode::Case { subject, arms } => {
            let arms = arms
                .iter()
                .map(|arm| {
                    let pattern = match &arm.pattern {
                        crate::ast::CasePattern::Text(text, _) => format!("{text:?}"),
                        crate::ast::CasePattern::Alternative { name, bind } => {
                            bind.as_ref().map_or_else(
                                || name.text.clone(),
                                |bind| format!("{}({})", name.text, bind.text),
                            )
                        }
                    };
                    format!("{pattern}:{}", canonical(&arm.value))
                })
                .collect::<Vec<_>>()
                .join(",");
            format!("case({},{arms})", canonical(subject))
        }
        ExprNode::Call { name, args } => format!(
            "{}({})",
            name.text,
            args.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
        ExprNode::Record(bindings) => format!(
            "{{{}}}",
            bindings
                .iter()
                .map(|binding| format!("{}={}", binding.name.text, canonical(&binding.value)))
                .collect::<Vec<_>>()
                .join(",")
        ),
        ExprNode::List(items) => format!(
            "[{}]",
            items.iter().map(canonical).collect::<Vec<_>>().join(",")
        ),
    }
}

fn binary(op: BinOp, left: &Expr, right: &Expr) -> String {
    let mut left_text = canonical(left);
    let mut right_text = canonical(right);
    let operator = match op {
        BinOp::Or => "||",
        BinOp::And => "&&",
        BinOp::Rel(rel) => rel_text(rel),
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
    };
    let reversed = match op {
        BinOp::Rel(RelOp::Gt) => Some(RelOp::Lt),
        BinOp::Rel(RelOp::Ge) => Some(RelOp::Le),
        _ => None,
    };
    let commutative = matches!(
        op,
        BinOp::Or | BinOp::And | BinOp::Add | BinOp::Mul | BinOp::Rel(RelOp::Eq | RelOp::Ne)
    );
    let operator = if let Some(rel) = reversed {
        std::mem::swap(&mut left_text, &mut right_text);
        rel_text(rel)
    } else {
        operator
    };
    if commutative && right_text < left_text {
        std::mem::swap(&mut left_text, &mut right_text);
    }
    format!("({left_text}{operator}{right_text})")
}

fn rel_text(rel: RelOp) -> &'static str {
    match rel {
        RelOp::Eq => "==",
        RelOp::Ne => "!=",
        RelOp::Le => "<=",
        RelOp::Ge => ">=",
        RelOp::Lt => "<",
        RelOp::Gt => ">",
    }
}

fn reads(expr: &Expr, root: &str, bound: &BTreeSet<String>) -> bool {
    match &expr.node {
        ExprNode::Name(name) => name == root && !bound.contains(name),
        ExprNode::Not(inner) | ExprNode::Neg(inner) => reads(inner, root, bound),
        ExprNode::Binary(_, left, right) => reads(left, root, bound) || reads(right, root, bound),
        ExprNode::If(a, b, c) => {
            reads(a, root, bound) || reads(b, root, bound) || reads(c, root, bound)
        }
        ExprNode::Select(base, _) => reads(base, root, bound),
        ExprNode::Index(base, index) => reads(base, root, bound) || reads(index, root, bound),
        ExprNode::Macro { on, bind, body, .. } => {
            reads(on, root, bound) || reads_with_binding(body, root, bound, &bind.text)
        }
        ExprNode::Let { bind, value, body } => {
            reads(value, root, bound) || reads_with_binding(body, root, bound, &bind.text)
        }
        ExprNode::Fold {
            list,
            seed,
            acc,
            item,
            body,
            ..
        } => {
            if reads(list, root, bound) || reads(seed, root, bound) {
                return true;
            }
            let mut inner = bound.clone();
            inner.insert(acc.text.clone());
            inner.insert(item.text.clone());
            reads(body, root, &inner)
        }
        ExprNode::Case { subject, arms } => {
            reads(subject, root, bound)
                || arms.iter().any(|arm| match &arm.pattern {
                    crate::ast::CasePattern::Text(_, _) => reads(&arm.value, root, bound),
                    crate::ast::CasePattern::Alternative { bind, .. } => bind.as_ref().map_or_else(
                        || reads(&arm.value, root, bound),
                        |name| reads_with_binding(&arm.value, root, bound, &name.text),
                    ),
                })
        }
        ExprNode::Call { args, .. } => args.iter().any(|arg| reads(arg, root, bound)),
        ExprNode::Record(bindings) => bindings
            .iter()
            .any(|binding| reads(&binding.value, root, bound)),
        ExprNode::List(items) => items.iter().any(|item| reads(item, root, bound)),
        ExprNode::Int(_)
        | ExprNode::Decimal(_)
        | ExprNode::Text(_)
        | ExprNode::Bool(_)
        | ExprNode::Null
        | ExprNode::Unit
        | ExprNode::TypeArg(_) => false,
    }
}

fn reads_with_binding(expr: &Expr, root: &str, bound: &BTreeSet<String>, name: &str) -> bool {
    let mut inner = bound.clone();
    inner.insert(name.to_owned());
    reads(expr, root, &inner)
}

/// Whether any expression of a state reads `root`, including assertions and outcomes.
#[must_use]
pub(super) fn state_reads(state: &State, root: &str) -> bool {
    let mut expressions = Vec::new();
    state_exprs(state, &mut expressions);
    expressions
        .into_iter()
        .any(|expression| expr_reads(expression, root))
}

fn push_assertions<'a>(assertions: &'a [Assertion], out: &mut Vec<&'a Expr>) {
    out.extend(assertions.iter().map(|assertion| &assertion.cond));
}

fn push_route<'a>(route: &'a Route, out: &mut Vec<&'a Expr>) {
    out.extend(route.set.iter().map(|binding| &binding.value));
    match &route.exit {
        crate::ast::Exit::Next(_) => {}
        crate::ast::Exit::Succeed(expr) => out.push(expr),
        crate::ast::Exit::Fail { err, cause } => {
            out.push(err);
            out.push(cause);
        }
    }
}

fn push_outcomes<'a>(outcomes: &'a Outcomes, out: &mut Vec<&'a Expr>) {
    push_route(&outcomes.ok, out);
}

fn push_source<'a>(source: &'a crate::ast::Source, out: &mut Vec<&'a Expr>) {
    match source {
        crate::ast::Source::Items(expr) => out.push(expr),
        crate::ast::Source::Reader { args, .. } => out.push(args),
    }
}

fn push_sink<'a>(sink: &'a crate::ast::Sink, out: &mut Vec<&'a Expr>) {
    if let crate::ast::Sink::Writer { args, .. } = sink {
        out.push(args);
    }
}

#[allow(clippy::too_many_lines)]
fn state_exprs<'a>(state: &'a State, out: &mut Vec<&'a Expr>) {
    push_assertions(&state.asserts, out);
    match &state.kind {
        StateKind::Pass(route) => push_route(route, out),
        StateKind::Choice { whens, otherwise } => {
            for when in whens {
                out.push(&when.cond);
                push_route(&when.route, out);
            }
            push_route(otherwise, out);
        }
        StateKind::WaitFor { dur, .. } => out.push(dur),
        StateKind::WaitUntil { until, .. } => out.push(until),
        StateKind::Succeed(expr) => out.push(expr),
        StateKind::Fail { err, cause } => {
            out.push(err);
            out.push(cause);
        }
        StateKind::Task(task) => {
            out.push(&task.args);
            push_assertions(&task.expects, out);
            push_outcomes(&task.outcomes, out);
        }
        StateKind::Http(http) => {
            out.extend([&http.path, &http.headers, &http.query, &http.body]);
            push_assertions(&http.expects, out);
            push_outcomes(&http.outcomes, out);
        }
        StateKind::Parallel(parallel) => {
            out.extend(parallel.branches.iter().map(|branch| &branch.arg));
            push_outcomes(&parallel.outcomes, out);
        }
        StateKind::Map(map) => {
            push_quantity(&map.conc, out);
            push_quantity(&map.tol_cnt, out);
            push_quantity(&map.tol_pct, out);
            push_source(&map.source, out);
            out.push(&map.selector);
            if let Some(batcher) = &map.batcher {
                push_quantity(&batcher.max_items, out);
                push_quantity(&batcher.max_bytes, out);
                out.push(&batcher.input);
            }
            push_sink(&map.sink, out);
            push_outcomes(&map.outcomes, out);
        }
        StateKind::Reduce(reduce) => {
            out.push(&reduce.init);
            push_source(&reduce.source, out);
            out.push(&reduce.selector);
            push_outcomes(&reduce.outcomes, out);
        }
        StateKind::Loop(loop_) => {
            out.extend([&loop_.init, &loop_.until]);
            push_outcomes(&loop_.outcomes, out);
        }
        StateKind::Call(call) => {
            out.push(&call.args);
            push_assertions(&call.expects, out);
            push_outcomes(&call.outcomes, out);
        }
        StateKind::Ask(ask) => {
            out.push(&ask.value);
            push_assertions(&ask.expects, out);
            push_outcomes(&ask.outcomes, out);
        }
        StateKind::Event(event) => {
            out.push(&event.key);
            push_assertions(&event.expects, out);
            push_outcomes(&event.outcomes, out);
        }
        StateKind::Observe { outcomes, .. } => push_outcomes(outcomes, out),
        StateKind::ReportFail { value, to, .. } => {
            out.push(value);
            push_duration(to, out);
        }
    }
}

fn push_quantity<'a>(quantity: &'a crate::ast::Quantity, out: &mut Vec<&'a Expr>) {
    if let crate::ast::Quantity::Computed(expr) = quantity {
        out.push(expr);
    }
}

fn push_duration<'a>(duration: &'a crate::ast::Duration, out: &mut Vec<&'a Expr>) {
    if let crate::ast::Duration::Computed(expr, _) = duration {
        out.push(expr);
    }
}
