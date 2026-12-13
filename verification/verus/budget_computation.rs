// `total.checked_add` -> crates/vb_core/src/budget/loop_body.rs:42-45
// `count.checked_add` -> crates/vb_core/src/budget/loop_region.rs:42-47
//        -> crates/vb_core/src/budget/loop_body.rs:234-239
//        -> crates/vb_core/src/budget/loop_body.rs:240-245
//        -> crates/vb_core/src/budget/reachable.rs:168-170
//        -> crates/vb_core/src/budget/reachable.rs:171-173
//        -> crates/vb_core/src/budget/loop_body.rs:246, 251-267
//     `u64::from(*limit)` guarantee at budget/loop_body.rs:55, 70).
//     checked_add at budget/reachable.rs:168-170).
//     (budget/loop_body.rs:246, 251-267) always pushes `done` on the stack
use vstd::prelude::*;

verus! {

#[path = "extern_budget_computation.rs"]
mod production;

pub use production::{
    BudgetError,
    BudgetTraversalError,
    CompiledNode,
    CompiledNodeKind,
    NodeContinuation,
    ResourceContract,
    SlotIdx,
    StepIdx,
    body_region_step_increment,
    checked_step_add,
    collect_start_update_metrics,
    count_and_push_loop_body,
    count_total_steps_step_increment,
    push_done_continuation,
};

// `max_gather_items` arithmetic (budget/reachable.rs:171-173).
#[allow(non_upper_case_globals)]
pub const U32_MAX: u32 = 4_294_967_295;

// bound on `total` step arithmetic (budget/loop_body.rs:42, 235, 240-245, budget/loop_region.rs:42-47).
#[allow(non_upper_case_globals)]
pub const U64_MAX: u64 = 18_446_744_073_709_551_615;

// budget/loop_body.rs:55, 70 and the `max_gather_items.checked_add(*limit)` at
// budget/reachable.rs:172).
#[allow(non_upper_case_globals)]
pub const COLLECT_LIMIT_MAX: u32 = 4_294_967_295;

pub open spec fn spec_u32_max() -> int {
    U32_MAX as int
}

pub open spec fn spec_u64_max() -> int {
    U64_MAX as int
}

// (`u64::from(*limit)` at budget/loop_body.rs:55, 70 preserves the u32 limit value
pub open spec fn spec_collect_limit_max() -> int {
    COLLECT_LIMIT_MAX as int
}

// `iter_count.max(1)` adjustment at `crates/vb_core/src/budget/loop_body.rs:233`.
pub open spec fn spec_effective_iter_count(iter_count: u64) -> int {
    if iter_count == 0u64 {
        1int
    } else {
        iter_count as int
    }
}

pub open spec fn spec_checked_mul_u64_ok(a: int, b: int) -> bool {
    a >= 0 && b >= 0 && a * b <= spec_u64_max()
}

pub open spec fn spec_checked_add_u64_ok(a: int, b: int) -> bool {
    a >= 0 && b >= 0 && a + b <= spec_u64_max()
}

pub open spec fn spec_checked_add_u32_ok(a: int, b: int) -> bool {
    a >= 0 && b >= 0 && a + b <= spec_u32_max()
}

// computation at `crates/vb_core/src/budget/reachable.rs:164-165`.
pub open spec fn spec_collect_pages(limit: u32, page_size: u32) -> int {
    let per_page = if page_size == 0u32 {
        1int
    } else {
        page_size as int
    };
    if limit == 0u32 {
        0int
    } else {
        ((limit as int) + per_page - 1) / per_page
    }
}

// `find_node_position` at `crates/vb_core/src/budget.rs:146-150`:
pub open spec fn spec_find_scan(nodes: Seq<CompiledNode>, step: StepIdx, start: int) -> Option<int>
    decreases nodes.len() - start,
{
    if start < 0 || start >= nodes.len() {
        None
    } else if nodes[start].id == step {
        Some(start)
    } else {
        spec_find_scan(nodes, step, start + 1)
    }
}

// `crates/vb_core/src/budget.rs:133-157`: the direct-index fast
pub open spec fn spec_find_position(
    nodes: Seq<CompiledNode>,
    step: StepIdx,
    node_count: int,
) -> Option<int> {
    let direct = step.0 as int;
    if direct < node_count && direct < nodes.len() && nodes[direct].id == step {
        Some(direct)
    } else {
        match spec_find_scan(nodes, step, 0) {
            Some(p) => Some(p),
            None => {
                if direct < node_count {
                    Some(direct)
                } else {
                    None
                }
            },
        }
    }
}

// `push_done_continuation` at `crates/vb_core/src/budget/loop_body.rs:258-265`:
pub open spec fn spec_push_next_id(nodes: Seq<CompiledNode>, done_pos: int) -> Option<StepIdx> {
    if done_pos >= 0 && done_pos < nodes.len() {
        match nodes[done_pos].routing.next {
            NodeContinuation::End => {
                if done_pos + 1 < nodes.len() {
                    Some(nodes[done_pos + 1].id)
                } else {
                    None
                }
            },
            NodeContinuation::Step(_) => None,
        }
    } else {
        None
    }
}

// `crates/vb_core/src/budget/loop_body.rs:251-267`: the stack after the push,
pub open spec fn spec_push_done_stack(
    nodes: Seq<CompiledNode>,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
) -> Option<Seq<StepIdx>> {
    match spec_find_position(nodes, done, node_count) {
        Some(p) => {
            match spec_push_next_id(nodes, p) {
                Some(next) => Some(stack.push(next).push(done)),
                None => Some(stack.push(done)),
            }
        },
        None => None,
    }
}

pub open spec fn spec_body_error_exits(
    nodes: Seq<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    start: int,
) -> Seq<StepIdx>
    decreases nodes.len() - start,
{
    if start < 0 || start >= nodes.len() {
        Seq::empty()
    } else {
        let tail = spec_body_error_exits(nodes, body, done, start + 1);
        if body.0 <= nodes[start].id.0 && nodes[start].id.0 < done.0 {
            match nodes[start].routing.error {
                production::production_inner::ErrorRouting::Handler { handler, .. } => {
                    if handler.0 >= done.0 {
                        seq![handler] + tail
                    } else {
                        tail
                    }
                },
                production::production_inner::ErrorRouting::None => tail,
            }
        } else {
            tail
        }
    }
}

pub open spec fn spec_push_loop_body_stack(
    nodes: Seq<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
) -> Option<Seq<StepIdx>> {
    match spec_push_done_stack(nodes, done, node_count, stack) {
        Some(done_stack) => Some(done_stack + spec_body_error_exits(nodes, body, done, 0)),
        None => None,
    }
}

// `crates/vb_core/src/budget/loop_body.rs:222-249`.
pub assume_specification[ production::count_and_push_loop_body ](
    _body_count: u64,
    _iter_count: u64,
    _total: u64,
    nodes: &Vec<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    node_count: usize,
    stack: &mut Vec<StepIdx>,
) -> (result: Result<u64, BudgetError>)
    ensures
        match result {
            Ok(new_total) => new_total == _total + _body_count * spec_effective_iter_count(
                _iter_count,
            ) && spec_push_loop_body_stack(nodes@, body, done, node_count as int, (*old(stack))@)
                == Some((*final(stack))@),
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == u64::MAX && limit
                == u64::MAX && (*final(stack))@ == (*old(stack))@ && (!spec_checked_mul_u64_ok(
                _body_count as int,
                spec_effective_iter_count(_iter_count),
            ) || !spec_checked_add_u64_ok(
                _total as int,
                _body_count as int * spec_effective_iter_count(_iter_count),
            ) || spec_push_loop_body_stack(nodes@, body, done, node_count as int, (*old(stack))@)
                == None::<Seq<StepIdx>>),
        },
;

// `BudgetTraversalError` `crates/vb_core/src/budget/traversal_error.rs:33-40`, which collapses every
// Mirrors `crates/vb_core/src/budget/loop_body.rs:251-267`.
pub assume_specification[ production::push_done_continuation ](
    nodes: &Vec<CompiledNode>,
    done: StepIdx,
    node_count: usize,
    stack: &mut Vec<StepIdx>,
) -> (result: Result<(), BudgetError>)
    ensures
        match result {
            Ok(()) => spec_push_done_stack(nodes@, done, node_count as int, (*old(stack))@) == Some(
                (*final(stack))@,
            ),
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == u64::MAX && limit
                == u64::MAX && spec_push_done_stack(nodes@, done, node_count as int, (*old(stack))@)
                == None::<Seq<StepIdx>>,
        },
;

// `left + right <= u64::MAX`. Mirrors `crates/vb_core/src/budget/loop_body.rs:213-218`.
pub assume_specification[ production::checked_step_add ](left: u64, right: u64) -> (result: Result<
    u64,
    BudgetTraversalError,
>)
    ensures
        match result {
            Ok(v) => v == left + right,
            Err(BudgetTraversalError::StepCountOverflow { actual }) => actual == u64::MAX && left
                + right > u64::MAX,
            Err(_) => false,
        },
;

// Mirrors `crates/vb_core/src/budget/reachable.rs:164-176`.
pub assume_specification[ production::collect_start_update_metrics ](
    max_gather_pages: u32,
    max_gather_items: u32,
    limit: u32,
    page_size: u32,
) -> (result: Result<(u32, u32), BudgetTraversalError>)
    ensures
        match result {
            Ok(pair) => pair.0 as int == max_gather_pages as int + spec_collect_pages(
                limit,
                page_size,
            ) && pair.1 as int == max_gather_items as int + limit as int,
            Err(BudgetTraversalError::StepCountOverflow { actual }) => actual == u64::MAX && (
            spec_collect_pages(limit, page_size) > spec_u32_max() || max_gather_pages as int
                + spec_collect_pages(limit, page_size) > spec_u32_max() || max_gather_items as int
                + limit as int > spec_u32_max()),
            Err(_) => false,
        },
;

// Mirrors `crates/vb_core/src/budget/loop_body.rs:42-45`.
#[allow(dead_code)]
pub assume_specification[ production::count_total_steps_step_increment ](
    total: u64,
    current: StepIdx,
) -> (result: Result<u64, BudgetTraversalError>)
    ensures
        match result {
            Ok(v) => v == total + 1,
            Err(BudgetTraversalError::StepOutOfBounds { step }) => step.0 == current.0 && total
                == u64::MAX,
            Err(_) => false,
        },
;

// `crates/vb_core/src/budget/loop_region.rs:42-47`.
#[allow(dead_code)]
pub assume_specification[ production::body_region_step_increment ](count: u64) -> (result: Result<
    u64,
    BudgetError,
>)
    ensures
        match result {
            Ok(v) => v == count + 1,
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == u64::MAX && limit
                == u64::MAX,
        },
;

// `crates/vb_core/src/budget/loop_body.rs:42-45`.
#[allow(dead_code)]
pub fn exec_count_total_steps_step_increment(total: u64, current: StepIdx) -> (result: Result<
    u64,
    BudgetTraversalError,
>)
    ensures
        match result {
            Ok(v) => v == total + 1,
            Err(BudgetTraversalError::StepOutOfBounds { step }) => step.0 == current.0 && total
                == u64::MAX,
            Err(_) => false,
        },
{
    count_total_steps_step_increment(total, current)
}

// `count_body_region_nodes`. Mirrors `crates/vb_core/src/budget/loop_region.rs:42-47`.
#[allow(dead_code)]
pub fn exec_body_region_step_increment(count: u64) -> (result: Result<u64, BudgetError>)
    ensures
        match result {
            Ok(v) => v == count + 1,
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == u64::MAX && limit
                == u64::MAX,
        },
{
    body_region_step_increment(count)
}

// `crates/vb_core/src/budget/loop_body.rs:222-249` (the
// accumulation plus the `push_done_continuation` call at `crates/vb_core/src/budget/loop_body.rs:246`).
#[allow(dead_code)]
pub fn exec_count_and_push_loop_body(
    body_count: u64,
    iter_count: u64,
    total: u64,
    nodes: &Vec<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    node_count: usize,
    stack: &mut Vec<StepIdx>,
) -> (result: Result<u64, BudgetError>)
    ensures
        match result {
            Ok(new_total) => new_total == total + body_count * spec_effective_iter_count(iter_count)
                && spec_push_loop_body_stack(nodes@, body, done, node_count as int, (*old(stack))@)
                == Some((*final(stack))@),
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == u64::MAX && limit
                == u64::MAX && (*final(stack))@ == (*old(stack))@ && (!spec_checked_mul_u64_ok(
                body_count as int,
                spec_effective_iter_count(iter_count),
            ) || !spec_checked_add_u64_ok(
                total as int,
                body_count as int * spec_effective_iter_count(iter_count),
            ) || spec_push_loop_body_stack(nodes@, body, done, node_count as int, (*old(stack))@)
                == None::<Seq<StepIdx>>),
        },
{
    count_and_push_loop_body(body_count, iter_count, total, nodes, body, done, node_count, stack)
}

// `crates/vb_core/src/budget/loop_body.rs:246` and the callee at
// `crates/vb_core/src/budget/loop_body.rs:251-267`.
#[allow(dead_code)]
pub fn exec_push_done_continuation(
    nodes: &Vec<CompiledNode>,
    done: StepIdx,
    node_count: usize,
    stack: &mut Vec<StepIdx>,
) -> (result: Result<(), BudgetError>)
    ensures
        match result {
            Ok(()) => spec_push_done_stack(nodes@, done, node_count as int, (*old(stack))@) == Some(
                (*final(stack))@,
            ),
            Err(BudgetError::TotalStepsExceeded { actual, limit }) => actual == u64::MAX && limit
                == u64::MAX && spec_push_done_stack(nodes@, done, node_count as int, (*old(stack))@)
                == None::<Seq<StepIdx>>,
        },
{
    push_done_continuation(nodes, done, node_count, stack)
}

// `update_workflow_metrics` at `crates/vb_core/src/budget/reachable.rs:164-176`.
#[allow(dead_code)]
pub fn exec_collect_start_update_metrics(
    max_gather_pages: u32,
    max_gather_items: u32,
    limit: u32,
    page_size: u32,
) -> (result: Result<(u32, u32), BudgetTraversalError>)
    ensures
        match result {
            Ok(pair) => pair.0 as int == max_gather_pages as int + spec_collect_pages(
                limit,
                page_size,
            ) && pair.1 as int == max_gather_items as int + limit as int,
            Err(BudgetTraversalError::StepCountOverflow { actual }) => actual == u64::MAX && (
            spec_collect_pages(limit, page_size) > spec_u32_max() || max_gather_pages as int
                + spec_collect_pages(limit, page_size) > spec_u32_max() || max_gather_items as int
                + limit as int > spec_u32_max()),
            Err(_) => false,
        },
{
    collect_start_update_metrics(max_gather_pages, max_gather_items, limit, page_size)
}

//      u32::MAX as u64` (production guard at budget/loop_body.rs:55, 70).
//      `product` are both u64 (production checked_add at budget/loop_body.rs:241).
//      `pages <= u32::MAX` (production checked_add at budget/reachable.rs:168-170).
//      operands are u32 (production checked_add at budget/reachable.rs:171-173).
//      while `total < u64::MAX` (production at budget/loop_body.rs:42-45).
//   6. The done-continuation push (production at budget/loop_body.rs:251-267)
//   7. The node lookup (production at crates/vb_core/src/budget.rs:133-157) fails
// Mirrors the production guard at `crates/vb_core/src/budget/loop_body.rs:55, 70`:
pub proof fn lemma_collect_budget_multiplication(iter_count: u64)
    requires
        iter_count <= spec_collect_limit_max(),
    ensures
        spec_effective_iter_count(iter_count) <= spec_u64_max(),
{
    if iter_count == 0u64 {
        assert(spec_effective_iter_count(iter_count) == 1);
    } else {
        assert(spec_effective_iter_count(iter_count) == iter_count as int);
        assert(spec_effective_iter_count(iter_count) <= spec_collect_limit_max());
    }
    assert(spec_collect_limit_max() <= spec_u64_max());
}

pub proof fn lemma_limit_zero_valid(page_size: u32) {
    assert(spec_collect_pages(0, page_size) == 0);
    assert(spec_checked_add_u32_ok(0, spec_collect_pages(0, page_size)));
    assert(spec_checked_add_u32_ok(0, 0));
}

// `pages = ceil(limit / per_page)` at `crates/vb_core/src/budget/reachable.rs:164-165`.
pub proof fn lemma_collect_pages_arithmetic() {
    assert(spec_collect_pages(10, 3) == 4) by (compute);
    assert(spec_collect_pages(9, 3) == 3) by (compute);
    assert(spec_collect_pages(7, 0) == 7) by (compute);
    assert(spec_collect_pages(1, u32::MAX) == 1) by (compute);
}

pub proof fn lemma_limit_one_valid() {
    assert(spec_checked_mul_u64_ok(1, 1));
    assert(spec_checked_add_u32_ok(0, 1));
}

pub proof fn lemma_limit_max_with_one_body() {
    let body_count: int = 1;
    let iter_count: int = spec_collect_limit_max();
    assert(spec_checked_mul_u64_ok(body_count, iter_count));
}

pub proof fn lemma_limit_max_items_overflow() {
    assert(1 + spec_collect_limit_max() > spec_collect_limit_max());
    assert(!spec_checked_add_u32_ok(1, spec_collect_limit_max()));
}

pub proof fn lemma_default_budget_valid() {
    assert(spec_collect_pages(1, 1) == 1);
    assert(spec_checked_add_u32_ok(0, spec_collect_pages(1, 1)));
    assert(spec_checked_add_u32_ok(0, 1));
}

// `crates/vb_core/src/budget/loop_body.rs:42-45`. While `total < u64::MAX`
pub proof fn lemma_per_step_increment_ok(total: u64)
    requires
        total < u64::MAX,
    ensures
        (total as int) + 1 <= spec_u64_max(),
{
    assert(total < u64::MAX);
    assert((total as int) + 1 <= spec_u64_max());
}

// at `crates/vb_core/src/budget/loop_body.rs:42-45`.
pub proof fn lemma_per_step_increment_overflow_at_u64_max() {
    assert(spec_u64_max() + 1 > spec_u64_max());
}

// `crates/vb_core/src/budget/loop_body.rs:258-265`.
pub proof fn lemma_push_done_next_iff_end(nodes: Seq<CompiledNode>, pos: int)
    requires
        0 <= pos,
        pos < nodes.len(),
    ensures
        spec_push_next_id(nodes, pos) != None::<StepIdx> == (match nodes[pos].routing.next {
            NodeContinuation::End => pos + 1 < nodes.len(),
            NodeContinuation::Step(_) => false,
        }),
{
}

pub proof fn lemma_push_done_error_iff_unfindable(
    nodes: Seq<CompiledNode>,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
)
    ensures
        (spec_push_done_stack(nodes, done, node_count, stack) == None::<Seq<StepIdx>>) == (
        spec_find_position(nodes, done, node_count) == None::<int>),
{
}

// `crates/vb_core/src/budget/loop_body.rs:251-267`: `stack.push(done)` is
pub proof fn lemma_push_done_stack_ends_with_done(
    nodes: Seq<CompiledNode>,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
    pos: int,
)
    requires
        spec_find_position(nodes, done, node_count) == Some(pos),
    ensures
        match spec_push_done_stack(nodes, done, node_count, stack) {
            Some(s) => (s.len() == stack.len() + 1 || s.len() == stack.len() + 2) && s[s.len() - 1]
                == done,
            None => false,
        },
{
    assert(spec_push_done_stack(nodes, done, node_count, stack) == match spec_push_next_id(
        nodes,
        pos,
    ) {
        Some(next) => Some(stack.push(next).push(done)),
        None => Some(stack.push(done)),
    });
    match spec_push_next_id(nodes, pos) {
        Some(next) => {
            assert(stack.push(next).push(done).len() == stack.len() + 2);
            assert(stack.push(next).push(done)[(stack.len() as int) + 1] == done);
        },
        None => {
            assert(stack.push(done).len() == stack.len() + 1);
            assert(stack.push(done)[stack.len() as int] == done);
        },
    }
}

pub proof fn lemma_loop_body_ok_stack_ends_with_done(
    nodes: Seq<CompiledNode>,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
    new_stack: Seq<StepIdx>,
    pos: int,
)
    requires
        spec_find_position(nodes, done, node_count) == Some(pos),
        spec_push_done_stack(nodes, done, node_count, stack) == Some(new_stack),
    ensures
        new_stack[new_stack.len() - 1] == done,
{
    lemma_push_done_stack_ends_with_done(nodes, done, node_count, stack, pos);
}

pub proof fn lemma_loop_body_stack_exact_suffix(
    nodes: Seq<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
    done_stack: Seq<StepIdx>,
)
    requires
        spec_push_done_stack(nodes, done, node_count, stack) == Some(done_stack),
    ensures
        spec_push_loop_body_stack(nodes, body, done, node_count, stack) == Some(
            done_stack + spec_body_error_exits(nodes, body, done, 0),
        ),
        (done_stack + spec_body_error_exits(nodes, body, done, 0)).len() == done_stack.len()
            + spec_body_error_exits(nodes, body, done, 0).len(),
        spec_body_error_exits(nodes, body, done, 0).len() > 0 ==> (done_stack
            + spec_body_error_exits(nodes, body, done, 0)).last() == spec_body_error_exits(
            nodes,
            body,
            done,
            0,
        ).last(),
{
}

pub proof fn lemma_loop_body_without_error_exits_ends_with_done(
    nodes: Seq<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    node_count: int,
    stack: Seq<StepIdx>,
    new_stack: Seq<StepIdx>,
    pos: int,
)
    requires
        spec_find_position(nodes, done, node_count) == Some(pos),
        spec_body_error_exits(nodes, body, done, 0) == Seq::<StepIdx>::empty(),
        spec_push_loop_body_stack(nodes, body, done, node_count, stack) == Some(new_stack),
    ensures
        new_stack.last() == done,
{
    lemma_push_done_stack_ends_with_done(nodes, done, node_count, stack, pos);
    match spec_push_done_stack(nodes, done, node_count, stack) {
        Some(done_stack) => {
            assert(done_stack + Seq::<StepIdx>::empty() =~= done_stack);
            assert(new_stack == done_stack);
        },
        None => {},
    }
}

pub proof fn lemma_declared_exit_order_witness() {
    let body = StepIdx(1);
    let done = StepIdx(3);
    let later = StepIdx(5);
    let inside = StepIdx(2);
    let node = CompiledNode {
        retry: None,
        id: inside,
        output: production::production_inner::NodeOutput::Discard,
        routing: production::production_inner::NodeRouting {
            next: NodeContinuation::Step(done),
            error: production::production_inner::ErrorRouting::Handler {
                handler: later,
                error_slot: None,
            },
        },
        kind: CompiledNodeKind::Nop,
    };
    let at_body = CompiledNode {
        id: body,
        routing: production::production_inner::NodeRouting {
            error: production::production_inner::ErrorRouting::Handler {
                handler: done,
                error_slot: None,
            },
            ..node.routing
        },
        ..node
    };
    let internal = CompiledNode {
        routing: production::production_inner::NodeRouting {
            error: production::production_inner::ErrorRouting::Handler {
                handler: inside,
                error_slot: None,
            },
            ..node.routing
        },
        ..node
    };
    let at_done = CompiledNode { id: done, ..node };
    let before = CompiledNode { id: StepIdx(0), ..node };
    let nodes = seq![node, internal, at_body, node, at_done, before];
    reveal_with_fuel(spec_body_error_exits, 7);
    assert(spec_body_error_exits(nodes, body, done, 0) == seq![later, done, later]);
    assert(spec_push_done_stack(nodes, done, 6, Seq::empty()) == Some(seq![done]));
    assert(spec_push_loop_body_stack(nodes, body, done, 6, Seq::empty()) == Some(
        seq![done, later, done, later],
    ));
    assert(seq![done, later, done, later].last() != done);
}

// `crates/vb_core/src/budget.rs:146-150`.
pub proof fn lemma_find_scan_none_iff(nodes: Seq<CompiledNode>, step: StepIdx, start: int)
    requires
        0 <= start,
        start <= nodes.len(),
    ensures
        (spec_find_scan(nodes, step, start) == None::<int>) == (forall|i: int|
            #![auto]
            start <= i < nodes.len() ==> nodes[i].id != step),
    decreases nodes.len() - start,
{
    if start >= nodes.len() {
        assert(spec_find_scan(nodes, step, start) == None::<int>);
        assert(forall|i: int| #![auto] start <= i < nodes.len() ==> nodes[i].id != step);
    } else if nodes[start].id == step {
        assert(spec_find_scan(nodes, step, start) == Some(start));
        assert(!(forall|i: int| #![auto] start <= i < nodes.len() ==> nodes[i].id != step));
    } else {
        lemma_find_scan_none_iff(nodes, step, start + 1);
        assert(spec_find_scan(nodes, step, start) == spec_find_scan(nodes, step, start + 1));
        assert((forall|i: int| #![auto] start <= i < nodes.len() ==> nodes[i].id != step) == (
        forall|i: int| #![auto] start + 1 <= i < nodes.len() ==> nodes[i].id != step));
    }
}

// `crates/vb_core/src/budget.rs:133-157`: the direct fast path and
pub proof fn lemma_find_position_none_iff(nodes: Seq<CompiledNode>, step: StepIdx, node_count: int)
    ensures
        (spec_find_position(nodes, step, node_count) == None::<int>) == ((step.0 as int)
            >= node_count && (forall|i: int|
            #![auto]
            0 <= i < nodes.len() ==> nodes[i].id != step)),
{
    let direct = step.0 as int;
    lemma_find_scan_none_iff(nodes, step, 0);
    if direct < node_count {
        if direct < nodes.len() && nodes[direct].id == step {
            assert(spec_find_position(nodes, step, node_count) == Some(direct));
        } else if spec_find_scan(nodes, step, 0) != None::<int> {
            assert(spec_find_position(nodes, step, node_count) != None::<int>);
        } else {
            assert(spec_find_position(nodes, step, node_count) == Some(direct));
        }
        assert(spec_find_position(nodes, step, node_count) != None::<int>);
        assert(!(direct >= node_count && (forall|i: int|
            #![auto]
            0 <= i < nodes.len() ==> nodes[i].id != step)));
    } else {
        assert((spec_find_position(nodes, step, node_count) == None::<int>) == (spec_find_scan(
            nodes,
            step,
            0,
        ) == None::<int>));
    }
}

fn main() {
}

}
