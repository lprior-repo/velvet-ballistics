#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::compile_workflow;
use vb_core::{CompiledNodeKind, StepIdx};

fn make_choose_yaml(body_yaml: &str) -> Vec<u8> {
    format!(
        r#"version: velvet-ballistics/v1
name: test_choose_body
when:
  manual: {{}}
steps:
  - id: setup
    set:
      output: result
      value: "true"
  - id: pick
    choose:
      branches:
        - when: "$result"
          steps:
{body_yaml}
      otherwise: done
  - id: done
    finish:
      result: result
"#,
    )
    .into_bytes()
}

#[test]
fn compile_workflow_choose_body_set_success() -> Result<(), String> {
    let yaml = make_choose_yaml(
        r#"            - id: body_s
              set:
                output: out_0
                value: "42""#,
    );
    let wf = compile_workflow(&yaml)
        .map_err(|e| format!("must compile valid choose with Set body: {e:?}"))?;
    let node_count = wf.node_count();
    check_condition!(
        node_count >= 4,
        "workflow must have at least 4 nodes (setup + Choose + body + finish), got {node_count}"
    );
    let choose_node = wf
        .node(StepIdx::new(1))
        .ok_or_else(|| "node at index 1 must exist".to_owned())?;
    check_condition!(
        matches!(choose_node.kind, CompiledNodeKind::Choose { .. }),
        "node at index 1 must be Choose, got {:?}",
        choose_node.kind
    );
    let body_node = wf
        .node(StepIdx::new(2))
        .ok_or_else(|| "body node must exist".to_owned())?;
    check_condition!(
        matches!(body_node.kind, CompiledNodeKind::SetConst { .. }),
        "body node must be SetConst, got {:?}",
        body_node.kind
    );
    check_assert_eq!(
        body_node.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(3)),
        "body node must chain to finish node at index 3"
    );
    match &choose_node.kind {
        CompiledNodeKind::Choose { branches, .. } => {
            let first = branches
                .first()
                .ok_or_else(|| "must have at least one branch".to_owned())?;
            check_assert_eq!(
                first.target,
                StepIdx::new(2),
                "branch target must point to body node"
            );
            check_assert_eq!(
                wf.to_parts()
                    .expressions
                    .get(first.condition.as_usize())
                    .ok_or("missing condition")?
                    .ops
                    .as_ref(),
                &[vb_core::ExprOp::LoadSlot(vb_core::SlotIdx::ZERO)],
                "condition must read the setup output"
            );
        }
        _ => return Err("already asserted Choose".to_owned()),
    }
    Ok(())
}

#[test]
fn compile_workflow_choose_body_do_success() -> Result<(), String> {
    let yaml = make_choose_yaml(
        r#"            - id: body_do
              do:
                action: "1"
                input: "$result""#,
    );
    let wf = compile_workflow(&yaml)
        .map_err(|e| format!("must compile valid choose with Do body: {e:?}"))?;
    let node_count = wf.node_count();
    check_condition!(
        node_count >= 4,
        "workflow must have at least 4 nodes (setup + Choose + body + finish), got {node_count}"
    );
    let choose_node = wf
        .node(StepIdx::new(1))
        .ok_or_else(|| "node at index 1 must exist".to_owned())?;
    check_condition!(
        matches!(choose_node.kind, CompiledNodeKind::Choose { .. }),
        "node at index 1 must be Choose, got {:?}",
        choose_node.kind
    );
    let body_node = wf
        .node(StepIdx::new(2))
        .ok_or_else(|| "body node must exist".to_owned())?;
    check_condition!(
        matches!(body_node.kind, CompiledNodeKind::Do { .. }),
        "body node must be Do, got {:?}",
        body_node.kind
    );
    check_assert_eq!(
        body_node.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(3)),
        "Do body node must chain to finish node at index 3"
    );
    match &choose_node.kind {
        CompiledNodeKind::Choose { branches, .. } => {
            let first = branches
                .first()
                .ok_or_else(|| "must have at least one branch".to_owned())?;
            check_assert_eq!(
                first.target,
                StepIdx::new(2),
                "branch target must point to Do body node"
            );
            check_assert_eq!(
                wf.to_parts()
                    .expressions
                    .get(first.condition.as_usize())
                    .ok_or("missing condition")?
                    .ops
                    .as_ref(),
                &[vb_core::ExprOp::LoadSlot(vb_core::SlotIdx::ZERO)],
                "condition must read the setup output"
            );
        }
        _ => return Err("already asserted Choose".to_owned()),
    }
    Ok(())
}
