use super::{
    Expr,
    parse::{Check, LIMIT, SYNTAX},
};

pub(super) struct Node {
    pub(super) expr: Expr,
    pub(super) height: u8,
}

pub(super) fn literal(expr: Expr) -> Node {
    Node { expr, height: 0 }
}

pub(super) fn arity(name: &str) -> Option<usize> {
    match name {
        "none" => Some(0),
        "len" | "decimal" | "bytes_len" | "some" | "is_some" | "unique" | "encode64"
        | "decode64" | "ok" | "error" | "tag" => Some(1),
        "filter" | "map" | "get" | "or_default" | "contains" | "append" | "concat" | "at"
        | "merge" | "partition" | "payload" | "glob" | "split" => Some(2),
        "fold" | "ifelse" | "match_option" | "match_result" | "range" => Some(3),
        _ => None,
    }
}

const COLLECTIONS: [&str; 7] = [
    "map",
    "filter",
    "fold",
    "exists",
    "all",
    "exists_one",
    "match_option",
];

pub(super) fn finish(stack: &mut Vec<Node>, name: &str, n: usize) -> Check<()> {
    let base = stack.len().checked_sub(n).ok_or(SYNTAX)?;
    let lambda = COLLECTIONS.contains(&name);
    let mut args = Vec::with_capacity(n);
    let mut height = 1;
    for (i, child) in stack.drain(base..).enumerate() {
        let cost = if (lambda && i.checked_add(1) == Some(n)) || (name == "match_result" && i > 0) {
            2
        } else {
            1
        };
        height = height.max(child.height.checked_add(cost).ok_or(LIMIT)?);
        if height > 10 {
            return Err(LIMIT);
        }
        args.push(child.expr);
    }
    let expr = if name == "[]" {
        Expr::List(args)
    } else {
        Expr::Call(name.to_owned(), args)
    };
    stack.push(Node { expr, height });
    Ok(())
}
