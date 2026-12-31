#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use proptest::prelude::*;
use vb_compile::compile_workflow;
use vb_core::workflow::NodeContinuation;
use vb_core::{CompiledNodeKind, ids::StepIdx};

fn node_at(wf: &vb_core::CompiledWorkflow, step: u16) -> Option<&vb_core::CompiledNode> {
    wf.node(StepIdx::new(step))
}

fn collect_header() -> String {
    let mut yaml = String::from(
        "version: velvet-ballistics/v1\nname: collect_test\nwhen:\n  manual: {}\ninputs:\n",
    );
    for i in 0..10 {
        yaml.push_str(&format!("  pages{i}: {{is: list, of: number, max: 16}}\n"));
    }
    yaml.push_str("steps:\n");
    yaml
}

fn collect_yaml(
    source_slot: &str,
    pages: Option<u32>,
    items: Option<u32>,
    set_value: &str,
) -> String {
    let mut yaml = collect_header();
    yaml.push_str("  - id: collect_pages\n    collect:\n");
    yaml.push_str("      variable: batch\n");
    yaml.push_str(&format!("      source: \"$input.pages{source_slot}\"\n"));
    if let Some(p) = pages {
        yaml.push_str(&format!("      pages: {p}\n"));
    }
    if let Some(i) = items {
        yaml.push_str(&format!("      items: {i}\n"));
    }
    yaml.push_str("      steps:\n");
    yaml.push_str("        - id: remember_page\n");
    yaml.push_str("          set:\n");
    yaml.push_str("            output: page_seen\n");
    yaml.push_str(&format!("            value: \"{set_value}\"\n"));
    yaml.push_str("  - id: done\n    finish:\n      result: $input.pages0\n");
    yaml
}

fn collect_yaml_with_preamble(source_slot: &str, pages: Option<u32>, items: Option<u32>) -> String {
    let mut yaml = collect_header();
    yaml.push_str("  - id: setup_a\n    set:\n      output: a\n      value: \"10\"\n");
    yaml.push_str("  - id: setup_b\n    set:\n      output: b\n      value: \"20\"\n");
    yaml.push_str("  - id: collect_pages\n    collect:\n");
    yaml.push_str("      variable: batch\n");
    yaml.push_str(&format!("      source: \"$input.pages{}\"\n", source_slot));
    if let Some(p) = pages {
        yaml.push_str(&format!("      pages: {}\n", p));
    }
    if let Some(i) = items {
        yaml.push_str(&format!("      items: {}\n", i));
    }
    yaml.push_str("      steps:\n");
    yaml.push_str("        - id: remember_page\n");
    yaml.push_str("          set:\n");
    yaml.push_str("            output: page_seen\n");
    yaml.push_str("            value: \"42\"\n");
    yaml.push_str("  - id: done\n    finish:\n      result: $input.pages0\n");
    yaml
}

fn collect_yaml_pages_only() -> String {
    collect_yaml("0", Some(1), None, "7")
}

#[derive(Debug, Clone)]
struct CollectParams {
    source: String,
    pages: Option<u32>,
    items: Option<u32>,
    set_value: String,
}

fn collect_params_strategy() -> impl Strategy<Value = CollectParams> {
    (
        source_digit_str(),
        (1..=4u32).prop_map(Some),
        proptest::option::of(1..=4u32),
        (0..1000u32).prop_map(|n| n.to_string()),
    )
        .prop_map(|(source, pages, items, set_value)| CollectParams {
            source,
            pages,
            items,
            set_value,
        })
}

fn source_digit_str() -> impl Strategy<Value = String> {
    "[0-9]".prop_map(|s: String| s)
}

proptest! {
    #[test]
    fn collect_four_nodes_consecutive_ids(
        params in collect_params_strategy(),
    ) {
        let yaml = collect_yaml(&params.source, params.pages, params.items, &params.set_value);
        let result = compile_workflow(yaml.as_bytes());

        let wf = result.map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
        {
            prop_assert!(wf.node_count() >= 5,
                "workflow with collect should have at least 5 nodes, got {}",
                wf.node_count());

            let start = node_at(&wf, 0).ok_or_else(|| TestCaseError::fail("node 0 must exist"))?;
            prop_assert_eq!(start.id.get(), 0,
                "CollectStart must have ID 0");
            prop_assert!(
                matches!(&start.kind, CompiledNodeKind::CollectStart { .. }),
                "node[0] must be CollectStart, got {:?}", start.kind
            );

            let set_node = node_at(&wf, 1).ok_or_else(|| TestCaseError::fail("node 1 must exist"))?;
            prop_assert_eq!(set_node.id.get(), 1,
                "body node must have ID 1 (id+1)");
            prop_assert!(
                matches!(&set_node.kind, CompiledNodeKind::SetConst { .. }),
                "node[1] must be SetConst, got {:?}", set_node.kind
            );

            let page = node_at(&wf, 2).ok_or_else(|| TestCaseError::fail("node 2 must exist"))?;
            prop_assert_eq!(page.id.get(), 2,
                "CollectNext must have ID 2 (id+2)");
            prop_assert!(
                matches!(&page.kind, CompiledNodeKind::CollectNext { .. }),
                "node[2] must be CollectNext, got {:?}", page.kind
            );

            let finish_node = node_at(&wf, 3).ok_or_else(|| TestCaseError::fail("node 3 must exist"))?;
            prop_assert_eq!(finish_node.id.get(), 3,
                "CollectFinish must have ID 3 (id+3)");
            prop_assert!(
                matches!(&finish_node.kind, CompiledNodeKind::CollectFinish { .. }),
                "node[3] must be CollectFinish, got {:?}", finish_node.kind
            );
        }
    }

    #[test]
    fn collect_four_consecutive_ids_after_preamble(
        source in source_digit_str(),
        pages in (1..=4u32).prop_map(Some),
        items in proptest::option::of(1..=4u32),
    ) {
        let yaml = collect_yaml_with_preamble(&source, pages, items);
        let result = compile_workflow(yaml.as_bytes());

        let wf = result.map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
        {
            let base: u16 = 2;

            prop_assert!(wf.node_count() >= 6,
                "workflow with preamble+collect should have at least 6 nodes, got {}",
                wf.node_count());

            let start = node_at(&wf, base).ok_or_else(|| TestCaseError::fail("CollectStart must exist"))?;
            prop_assert_eq!(start.id.get(), base);
            prop_assert!(
                matches!(&start.kind, CompiledNodeKind::CollectStart { .. }),
                "node at base must be CollectStart"
            );

            let body_node = node_at(&wf, base.saturating_add(1)).ok_or_else(|| TestCaseError::fail("body SetConst must exist"))?;
            prop_assert_eq!(body_node.id.get(), base.saturating_add(1));
            prop_assert!(
                matches!(&body_node.kind, CompiledNodeKind::SetConst { .. }),
                "node at base+1 must be SetConst"
            );

            let page = node_at(&wf, base.saturating_add(2)).ok_or_else(|| TestCaseError::fail("CollectNext must exist"))?;
            prop_assert_eq!(page.id.get(), base.saturating_add(2));
            prop_assert!(
                matches!(&page.kind, CompiledNodeKind::CollectNext { .. }),
                "node at base+2 must be CollectNext"
            );

            let finish_node = node_at(&wf, base.saturating_add(3)).ok_or_else(|| TestCaseError::fail("CollectFinish must exist"))?;
            prop_assert_eq!(finish_node.id.get(), base.saturating_add(3));
            prop_assert!(
                matches!(&finish_node.kind, CompiledNodeKind::CollectFinish { .. }),
                "node at base+3 must be CollectFinish"
            );
        }
    }
}

proptest! {
    #[test]
fn collect_start_fields_match_input_and_offsets_correct(
    source_digit in source_digit_str(),
    pages in (1..=4u32).prop_map(Some),
    items in proptest::option::of(1..=4u32),
) {
    let yaml = collect_yaml(&source_digit, pages, items, "42");
    let wf = compile_workflow(yaml.as_bytes()).map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
    {
        let source: u16 = source_digit.parse::<u16>().map_err(|e| TestCaseError::fail(format!("{e}")))?;
        let limit = pages.unwrap_or(1).checked_mul(items.unwrap_or(1)).ok_or_else(|| TestCaseError::fail("overflow compiled"))?;
        assert_canonical_collect_roles(&wf, source, limit, items.unwrap_or(1)).map_err(TestCaseError::fail)?;
    }
}

}

#[test]
fn collect_defaults_missing_items_to_one() -> Result<(), String> {
    let yaml = collect_yaml_pages_only();
    let result = compile_workflow(yaml.as_bytes());

    let wf = result.map_err(|e| {
        format!("collect with explicit pages and default items should compile: {e:?}")
    })?;

    let start = node_at(&wf, 0).ok_or_else(|| "CollectStart must exist".to_owned())?;
    match &start.kind {
        CompiledNodeKind::CollectStart {
            limit, page_size, ..
        } => {
            check_assert_eq!(
                limit.get(),
                1,
                "default limit (pages) should be 1 when omitted"
            );
            check_assert_eq!(
                *page_size,
                1,
                "default page_size (items) should be 1 when omitted"
            );
        }
        other => return Err(format!("expected CollectStart, got {other:?}")),
    }
    Ok(())
}

#[test]
fn step_idx_checked_add_three_at_boundary() {
    let valid = StepIdx::new(65532);
    let result = valid.checked_add(3);
    assert!(
        result.is_some(),
        "id = 65532 (u16::MAX - 3) should allow +3 offset"
    );
    if let Some(stepped) = result {
        assert_eq!(stepped.get(), 65535, "65532 + 3 = 65535 (u16::MAX)");
    }

    let overflow = StepIdx::new(65533);
    assert!(
        overflow.checked_add(3).is_none(),
        "id = 65533 (u16::MAX - 2) must return None for +3 offset"
    );
}

#[test]
fn step_idx_max_is_u16_max_minus_three_for_offset_three() {
    for offset in 0u16..=3u16 {
        let max_id = u16::MAX.saturating_sub(offset);
        let step = StepIdx::new(max_id);
        let result = step.checked_add(offset);
        assert!(
            result.is_some(),
            "id={max_id} should allow +{offset} offset"
        );
        if let Some(s) = result {
            assert_eq!(s.get(), max_id.saturating_add(offset));
        }
    }
    let over = StepIdx::new(u16::MAX.wrapping_sub(2));
    assert!(
        over.checked_add(3).is_none(),
        "id=65533 must fail for +3 offset"
    );
}

#[test]
fn collect_two_step_body_scales_edges() -> Result<(), String> {
    let yaml = String::from(
        "version: velvet-ballistics/v1\nname: collect_two\nwhen:\n  manual: {}\ninputs:\n  pages: {is: list, of: number, max: 16}\nsteps:\n  - id: collect_pages\n    collect:\n      variable: batch\n      source: \"$input.pages\"\n      pages: 1\n      items: 1\n      steps:\n        - id: first_page\n          set:\n            output: seen_a\n            value: \"7\"\n        - id: second_page\n          set:\n            output: seen_b\n            value: \"8\"\n  - id: done\n    finish:\n      result: $input.pages\n",
    );

    let result = compile_workflow(yaml.as_bytes());
    let wf = result.map_err(|e| format!("two-step collect should compile: {e:?}"))?;
    check_assert_eq!(
        wf.node_count(),
        6,
        "N=2 body emits 5 collect nodes + finish"
    );

    let start = node_at(&wf, 0).ok_or_else(|| "CollectStart must exist at id 0".to_owned())?;
    check_condition!(matches!(&start.kind, CompiledNodeKind::CollectStart { .. }));
    let advance = node_at(&wf, 3).ok_or_else(|| "CollectNext must exist at id 3".to_owned())?;
    check_condition!(matches!(
        &advance.kind,
        CompiledNodeKind::CollectNext { .. }
    ));
    let finish_node =
        node_at(&wf, 4).ok_or_else(|| "CollectFinish must exist at id 4".to_owned())?;
    check_condition!(matches!(
        &finish_node.kind,
        CompiledNodeKind::CollectFinish { .. }
    ));

    match &start.kind {
        CompiledNodeKind::CollectStart { body, done, .. } => {
            check_assert_eq!(body.get(), 1, "body = id+1 = 1");
            check_assert_eq!(done.get(), 4, "done = id+N+2 = 4");
        }
        _ => return Err("expected CollectStart".into()),
    }
    match &advance.kind {
        CompiledNodeKind::CollectNext { body, done, .. } => {
            check_assert_eq!(body.get(), 1, "advance body = id+1 = 1");
            check_assert_eq!(done.get(), 4, "advance done = id+N+2 = 4");
        }
        _ => return Err("expected CollectNext".into()),
    }
    Ok(())
}

#[test]
fn collect_with_moderate_preamble_has_correct_offsets() -> Result<(), String> {
    let mut yaml = String::from(
        "version: velvet-ballistics/v1\nname: collect_mod\nwhen:\n  manual: {}\ninputs:\n  pages: {is: list, of: number, max: 1}\nsteps:\n",
    );
    for i in 0u16..100u16 {
        yaml.push_str(&format!(
            "  - id: pre_{i}\n    set:\n      output: v_{i}\n      value: \"1\"\n"
        ));
    }
    yaml.push_str("  - id: collect_pages\n    collect:\n");
    yaml.push_str("      variable: batch\n");
    yaml.push_str("      source: \"$input.pages\"\n");
    yaml.push_str("      pages: 1\n");
    yaml.push_str("      items: 1\n");
    yaml.push_str("      steps:\n");
    yaml.push_str("        - id: remember_page\n");
    yaml.push_str("          set:\n");
    yaml.push_str("            output: page_seen\n");
    yaml.push_str("            value: \"7\"\n");
    yaml.push_str("  - id: done\n    finish:\n      result: $input.pages\n");

    let result = compile_workflow(yaml.as_bytes());
    let wf =
        result.map_err(|e| format!("collect after 100-step preamble should compile: {e:?}"))?;

    let start = node_at(&wf, 100).ok_or_else(|| "CollectStart must exist at id 100".to_owned())?;
    check_condition!(matches!(&start.kind, CompiledNodeKind::CollectStart { .. }));
    check_assert_eq!(start.id.get(), 100);

    let set_node = node_at(&wf, 101).ok_or_else(|| "SetConst must exist at id 101".to_owned())?;
    check_condition!(matches!(&set_node.kind, CompiledNodeKind::SetConst { .. }));

    let page = node_at(&wf, 102).ok_or_else(|| "CollectNext must exist at id 102".to_owned())?;
    check_condition!(matches!(&page.kind, CompiledNodeKind::CollectNext { .. }));

    let finish_node =
        node_at(&wf, 103).ok_or_else(|| "CollectFinish must exist at id 103".to_owned())?;
    check_condition!(matches!(
        &finish_node.kind,
        CompiledNodeKind::CollectFinish { .. }
    ));

    match &start.kind {
        CompiledNodeKind::CollectStart { body, done, .. } => {
            check_assert_eq!(body.get(), 101, "body = id+1 = 101");
            check_assert_eq!(done.get(), 103, "done = id+3 = 103");
        }
        _ => return Err("expected CollectStart".into()),
    }
    Ok(())
}

fn assert_canonical_collect_roles(
    wf: &vb_core::CompiledWorkflow,
    source: u16,
    expected_limit: u32,
    expected_page_size: u32,
) -> Result<(), String> {
    use vb_core::CompiledNodeKind;
    use vb_core::ids::{SlotIdx, StepIdx};

    if wf.node_count() != 5 {
        return Err(format!("expected 5 nodes, got {}", wf.node_count()));
    }

    let start = wf.node(StepIdx::new(0)).ok_or("missing node 0")?;
    if start.id != StepIdx::new(0) {
        return Err(format!("node 0 has wrong id: {:?}", start.id));
    }
    let collector = match &start.kind {
        CompiledNodeKind::CollectStart {
            source: src,
            limit,
            page_size,
            body,
            done,
        } => {
            if src.get() != source {
                return Err(format!(
                    "CollectStart source mismatch: {} vs {}",
                    src.get(),
                    source
                ));
            }
            if limit.get() != expected_limit {
                return Err(format!(
                    "CollectStart limit mismatch: {} vs {}",
                    limit.get(),
                    expected_limit
                ));
            }
            if *page_size != expected_page_size {
                return Err(format!(
                    "CollectStart page_size mismatch: {} vs {}",
                    *page_size, expected_page_size
                ));
            }
            if *body != StepIdx::new(1) {
                return Err(format!("CollectStart body mismatch: {:?} vs 1", *body));
            }
            if *done != StepIdx::new(3) {
                return Err(format!("CollectStart done mismatch: {:?} vs 3", *done));
            }
            start
                .output
                .slot()
                .ok_or("CollectStart has no output slot")?
        }
        other => return Err(format!("node 0 wrong kind: {:?}", other)),
    };

    let body = wf.node(StepIdx::new(1)).ok_or("missing node 1")?;
    if body.id != StepIdx::new(1) {
        return Err(format!("node 1 has wrong id: {:?}", body.id));
    }
    match &body.kind {
        CompiledNodeKind::SetConst { .. } => {}
        other => return Err(format!("node 1 wrong kind: {:?}", other)),
    }
    let body_result = body.output.slot().ok_or("SetConst has no output slot")?;
    if body.routing.next != NodeContinuation::Step(StepIdx::new(2)) {
        return Err(format!("node 1 next mismatch: {:?}", body.routing.next));
    }
    if SlotIdx::new(source).get() == collector.get() {
        return Err("source and collector slots are not distinct".to_string());
    }
    if SlotIdx::new(source).get() == body_result.get() {
        return Err("source and body_result slots are not distinct".to_string());
    }
    if collector.get() == body_result.get() {
        return Err("collector and body_result slots are not distinct".to_string());
    }

    let next = wf.node(StepIdx::new(2)).ok_or("missing node 2")?;
    if next.id != StepIdx::new(2) {
        return Err(format!("node 2 has wrong id: {:?}", next.id));
    }
    match &next.kind {
        CompiledNodeKind::CollectNext {
            collector_slot,
            body: b,
            done,
        } => {
            if *collector_slot != collector {
                return Err(format!(
                    "CollectNext collector mismatch: {:?} vs {:?}",
                    *collector_slot, collector
                ));
            }
            if *b != StepIdx::new(1) {
                return Err(format!("CollectNext body mismatch: {:?} vs 1", *b));
            }
            if *done != StepIdx::new(3) {
                return Err(format!("CollectNext done mismatch: {:?} vs 3", *done));
            }
        }
        other => return Err(format!("node 2 wrong kind: {:?}", other)),
    }

    let finish = wf.node(StepIdx::new(3)).ok_or("missing node 3")?;
    if finish.id != StepIdx::new(3) {
        return Err(format!("node 3 has wrong id: {:?}", finish.id));
    }
    match &finish.kind {
        CompiledNodeKind::CollectFinish { collector_slot } => {
            if *collector_slot != collector {
                return Err(format!(
                    "CollectFinish collector mismatch: {:?} vs {:?}",
                    *collector_slot, collector
                ));
            }
        }
        other => return Err(format!("node 3 wrong kind: {:?}", other)),
    }
    let finish_output = finish
        .output
        .slot()
        .ok_or("CollectFinish has no output slot")?;
    if finish_output == collector {
        return Err("finish output equals collector slot".to_string());
    }
    if finish_output == body_result {
        return Err("finish output equals body output slot".to_string());
    }
    if finish.routing.next != NodeContinuation::Step(StepIdx::new(4)) {
        return Err(format!("node 3 next mismatch: {:?}", finish.routing.next));
    }

    let term = wf.node(StepIdx::new(4)).ok_or("missing node 4")?;
    if term.id != StepIdx::new(4) {
        return Err(format!("node 4 has wrong id: {:?}", term.id));
    }
    match &term.kind {
        CompiledNodeKind::Finish { result } => {
            if *result != SlotIdx::new(0) {
                return Err(format!("Finish result mismatch: {:?} vs 0", *result));
            }
        }
        other => return Err(format!("node 4 wrong kind: {:?}", other)),
    }
    if term.routing.next != NodeContinuation::End {
        return Err(format!(
            "node 4 next should be End, got {:?}",
            term.routing.next
        ));
    }

    Ok(())
}

#[test]
fn canonical_collect_total_limit_and_distinct_roles() -> Result<(), String> {
    let yaml = collect_yaml("0", Some(3), Some(5), "42");
    let wf = compile_workflow(yaml.as_bytes()).map_err(|e| format!("{e:?}"))?;
    assert_canonical_collect_roles(&wf, 0, 15, 5)?;
    Ok(())
}

#[test]
fn canonical_collect_product_overflow_is_exact() -> Result<(), String> {
    let yaml = collect_yaml("0", Some(u32::MAX), Some(2), "42");
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            check_assert_eq!(
                errors,
                vb_compile::CompileErrors(vec![vb_compile::CompileError::StepFieldShape {
                    step: 0,
                    field: "collect",
                    expected: "pages * items must fit u32",
                }])
            );
        }
        Ok(_) => return Err("overflow compiled".into()),
    }
    Ok(())
}
