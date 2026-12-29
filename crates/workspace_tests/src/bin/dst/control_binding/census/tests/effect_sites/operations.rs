//! Explicit syntax candidates, not claims about which branch ran.
use syn::{Expr, ExprCall, ExprMethodCall};

pub(super) fn wrapper(call: &ExprMethodCall) -> bool {
    matches!(
        call.method.to_string().as_str(),
        "as_mut"
            | "borrow_mut"
            | "expect"
            | "get_mut"
            | "lock"
            | "map_err"
            | "read"
            | "try_borrow_mut"
            | "try_lock"
            | "try_read"
            | "try_write"
            | "unwrap"
            | "unwrap_or_else"
            | "write"
    )
}

pub(super) fn function(call: &ExprCall) -> bool {
    let Expr::Path(path) = call.func.as_ref() else {
        return false;
    };
    path.path.segments.last().is_some_and(|segment| {
        matches!(
            segment.ident.to_string().as_str(),
            "append"
                | "commit_submission"
                | "reserve_tenant_cost"
                | "release_tenant_cost"
                | "store_compiled_artifact"
                | "store_workflow_artifacts"
        )
    })
}

pub(super) fn method(call: &ExprMethodCall, shared: bool) -> bool {
    let name = call.method.to_string();
    let durable = [
        "ack",
        "acknowledge",
        "append_event",
        "append_journaled",
        "append_strict",
        "commit",
        "enqueue",
        "flush_batch",
        "persist",
        "send",
        "sync",
        "try_send",
    ];
    if durable.iter().any(|prefix| {
        name.strip_prefix(prefix)
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('_'))
    }) {
        return true;
    }
    if !shared {
        return false;
    }
    // RwLock::write() alone only acquires a guard. Write::write takes bytes.
    if name == "write" {
        return !call.args.is_empty();
    }
    matches!(
        name.as_str(),
        "and_modify"
            | "append"
            | "clear"
            | "delete"
            | "drain"
            | "extend"
            | "extend_from_slice"
            | "fetch_add"
            | "fetch_and"
            | "fetch_max"
            | "fetch_min"
            | "fetch_or"
            | "fetch_sub"
            | "fetch_update"
            | "fetch_xor"
            | "insert"
            | "or_default"
            | "or_insert"
            | "pop"
            | "pop_back"
            | "pop_front"
            | "push"
            | "push_back"
            | "push_front"
            | "remove"
            | "retain"
            | "resize"
            | "set"
            | "set_len"
            | "set_limits"
            | "sort"
            | "store"
            | "swap"
            | "truncate"
            | "update"
            | "recv"
            | "recv_timeout"
            | "release"
            | "write_all"
            | "write_vectored"
            | "try_recv"
            | "dequeue"
            | "compare_exchange"
            | "compare_exchange_weak"
            | "release_tenant_cost"
    )
}
